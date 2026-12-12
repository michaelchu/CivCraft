# CivCraft architecture review — 2026-12-10

Read-only review of the workspace through five lenses: **boundaries & layering**, **DRYness**, **organization**, **abstractions & data modeling**, and **rules-data provenance**. Each lens had its own reviewer agent. A separate skeptic agent then opened every cited location and tried to refute each finding. The skeptics refuted none of the 51 findings outright, but they downgraded 13. Every finding below shows the reviewer's severity, the verified severity and the skeptic's note. Recorded owner exceptions in `AGENTS.md` (religion, vassals, espionage, Great Leaders, Armies) were out of scope as design choices.

## Executive summary

The **crate-level architecture is healthy**. The real dependency graph matches the intended layering with no cycles: `civcraft-rules` is pure, mapgen and profile-schema are isolated, and consumers go through the `client`/`scenario` facades. Recent work also holds up: the client/Game decomposition, the shared step-cost function, typed requirement vocabularies and the validated `MapWrap`.

The debt sits **inside `civcraft-sim`**, mostly in three forms:

1. **The same rule answered in several places, with the answers already diverging.** This is the most important theme. "Can refuel here" has 5 definitions, `is_safe_ocean` has 2 that check different neighbor sets, and the AI's attack-legality checks use hardcoded unit lists while the combat executor reads ruleset flags. The AI's defense estimate contradicts `effect_table`, and river-crossing cost has 2 copies. These are live behavior differences, not just tidiness problems. The AI and pathfinding plan against rules the executor doesn't apply.
2. **Boundaries that exist in docs and naming but not in the compiler.** `pub use sim::*` re-exports everything, so every `pub fn` on `Simulation` reaches the facades. `layering_tests.rs` treats the whole sim crate as one layer, and the 11 subsystem folders flatten into one namespace with back-edges.
3. **Rule values hardcoded in sim instead of `civcraft-rules`.** Examples are corruption/waste/pollution (with dead `effect_table` rows), granary thresholds, per-government hurry/draft rules, building culture defined twice with 27 disagreements, and treaty valuations.

There are also **two likely real bugs**. Battlefield promotion updates `veteran_level` but not `veteran`, so the displayed rank and max HP go stale (AD-1). City removal by famine or upkeep skips religion and culture cleanup (AD-7).

Several docs no longer match the code. `ARCHITECTURE_EVALUATION.md` marks items Done that are only partly done, and many docs still use `src/rules/...`/`src/sim/...` paths from before the crate split (FREECIV_AI_ALGORITHM_AUDIT.md has 29 broken links).

### Health by crate

| Crate | Verdict |
|---|---|
| civcraft-rules | Good. Pure, with good provenance where TERR records are tested. Its `effect_table` lacks per-entry provenance and has dead and contradicted rows (R3, R4, R9). |
| civcraft-profile-schema, civcraft-tools | Good. Small and focused. |
| civcraft-mapgen | Good. Freeciv ports with source comments. |
| civcraft-scenarios / headless | Good. Uses the facades, but reaches AI internals through over-wide `pub` (B2). |
| civcraft-sim | Needs work. Duplicated rule predicates, unenforced internal boundaries, hardcoded rule values, raw-integer IDs. |
| root (client/desktop) | Fair. Names `Simulation` in production (B1), recomputes growth/production turns (DRY-7), and has a flat 76-module `client/` (ORG-9). |

## Top 5 to fix first

1. **Unify rule predicates the AI and executor disagree on: DRY-1, DRY-2, DRY-4 (and DRY-6).** Write one `can_refuel_at`, one `is_safe_ocean` (decide 6- or 8-way and pin it with a test), and route the AI/PF attack-legality checks through the same class-flag functions the executor uses. *Why first:* these are live divergences, the AI plans moves the executor will reject or allow differently, and each fix is S–M.
2. **Fix AD-1 (promotion leaves `veteran` stale) and AD-7 (city removal skips religion and culture cleanup).** Make one `set_veterancy` that writes both fields, and route all three removal paths through `remove_city_because`. *Why:* these are actual bugs, they're small, and they need regression tests.
3. **Make the AI defense estimate read `effect_table` (R1).** Delete `advisor_city_defend_bonus`'s private numbers and the third copy in `Base::defense_bonus`. *Why:* the AI is evaluating threats and research against wrong numbers (Town +50 instead of 0, Walls +100 at every size), which skews military AI decisions.
4. **Close the facade leak and teach the layering test about it: B1 and B4 (with B5 as a follow-on).** Add the four construct/load/save methods to `ClientSimulation`, drop `Simulation` from the `client` vocabulary, replace `pub use sim::*` with explicit modules, and extend `layering_tests.rs` to check facade-only imports. *Why:* until the compiler enforces it, every new `pub fn` is accidental API, and the other boundary cleanups would erode.
5. **Move hardcoded rule values into `civcraft-rules`, starting with R4 and R5 (both S), then R3 and R6.** Building culture should have one source (27 disagreements today). Read growth thresholds from the native granary table that's already loaded. *Why:* AGENTS.md requires traceable values, and these are cases where a definite source exists but is ignored.

**Worth scheduling after:** AD-5/AD-6 (typed IDs, and separating the "human = slot 0" assumption from `Player.ai`), which are large but the root of many off-by-kind risks. ORG-4 (the empty-world fixture copied 253 times). A doc-path sweep fixing the stale `src/rules`/`src/sim` links.

## Crate dependency graph (actual)

Solid arrows are normal dependencies, dashed are dev-only, and labels mark feature gates.

```mermaid
graph TD
  rules[civcraft-rules]
  schema[civcraft-profile-schema]
  mapgen[civcraft-mapgen]
  sim[civcraft-sim]
  scen[civcraft-scenarios]
  head[civcraft-headless]
  tools[civcraft-tools]
  root[civcraft root: client, desktop, bins]
  mapgen --> rules
  sim --> rules
  sim --> schema
  sim -. dev .-> mapgen
  scen --> rules
  scen --> sim
  scen -- "feature scenarios" --> mapgen
  head --> sim
  head --> scen
  head --> mapgen
  tools --> schema
  root --> head
  root -- "feature desktop" --> sim
  root -- "feature desktop" --> mapgen
  root -- "feature desktop" --> rules
```

This matches the intended layering, with two differences: `ARCHITECTURE_EVALUATION.md` still shows `sim → mapgen` as test-support and omits `sim → profile-schema`. Inside `civcraft-sim`, the cross-folder path counts (non-test) are agents→mobility 30, mobility→unit 37, unit→mobility 8, mobility→agents 7, state→unit 7. These undercount the real coupling, which goes through inherent `self.method()` calls on `Simulation`.

## Findings

Ordered by verified severity, then effort, within each lens. Severity column: reviewer → verified (skeptic verdict).

### Boundaries & layering

| ID | Severity | Effort | Finding |
|---|---|---|---|
| [B4](#b4) | med → **med** (confirmed) | S | `layering_tests.rs` treats all of civcraft-sim as one 'sim' layer, so it cannot enforce facade use, the core-to-projection direction, or subsystem order |
| [B5](#b5) | med → **med** (confirmed) | S | Sim subsystem folders do not enforce any order: a flat re-export plus glob imports let anything reach anything, and back edges already exist (mobility→agents, state→unit) |
| [B1](#b1) | high → **med** (partially) | M | Consumer facades (`civcraft_sim::client` and `::scenario`) only control which types are visible. Every `pub fn` on `Simulation` gets through them |
| [B3](#b3) | med → **med** (confirmed) | M | Religion, vassal and espionage desktop views and English display text sit in rule modules, outside the `client_views` projection layer |
| [B2](#b2) | med → **low** (partially) | S | AI advisor internals are `pub` in every build, including one `&mut self` mutator, only so scenarios can call them, despite the Drive trait's documented contract |
| [B7](#b7) | low → **low** (partially) | S | Presentation data (RGB palettes) sits in the lowest layer, civcraft-rules, and the sim colours headless minimaps itself |
| [B6](#b6) | med → **low** (partially) | M | The headless build of civcraft-sim silences dead-code warnings for the whole crate instead of gating desktop-only items |

#### B4

**`layering_tests.rs` treats all of civcraft-sim as one 'sim' layer, so it cannot enforce facade use, the core-to-projection direction, or subsystem order** — severity med → **med** (confirmed), effort S

Locations: [src/layering_tests.rs:19-64](../src/layering_tests.rs#L19), [src/layering_tests.rs:300-308](../src/layering_tests.rs#L300), [src/layering_tests.rs:325-373](../src/layering_tests.rs#L325), [src/layering_tests.rs:396-401](../src/layering_tests.rs#L396), [clippy.toml:7-16](../clippy.toml#L7)

**Evidence.** `WORKSPACE_CRATE_PREFIXES` maps `civcraft_sim::` to the single layer `sim`, so `civcraft_sim::client`, `civcraft_sim::review`, `civcraft_sim::scenario` and root-level `civcraft_sim::Simulation` are indistinguishable. Because sim's `lib.rs` has just `mod sim`, everything inside it (client_views, ui_review, agents, mobility) is one node. Other gaps: (a) `lib.rs` files are never scanned (`!known.contains(top)` at :400), and civcraft-mapgen's `lib.rs` holds production code (`seeded_map`). (b) A `use civcraft_headless as h;` alias is missed, because the prefix match needs `civcraft_headless::`. (c) Any path preceded by `:` is skipped (:329, :365), so `::civcraft_sim::x` is missed. (d) The review-fixture guard in `clippy.toml` uses `allow-invalid = true` (needed for headless builds), so renaming `ReviewFixture` or `review_fixture` silently disables it.

**Why it matters.** The docs (SIMULATION_STATE.md 'Module layering', ARCHITECTURE C5 'Done') present the scanner as enforcing the layering. The boundaries that actually drift (B1, B3, B5) are exactly the ones it cannot see. Today all external `civcraft_sim::` paths are `client`, `scenario` or test-only `review` (verified), but nothing keeps it that way.

**Direction.** Make three small additions to the existing scanner. (1) Outside civcraft-sim, a `civcraft_sim::<seg>` path must have `<seg>` in {client, scenario} in production code, or `review` in test code. (2) Inside civcraft-sim, non-test files outside `client*`, `ui_review` and `presentation/views` must not name `client_views`, `client_api` or `ui_review` (true today; only `military/raze.rs:263` does, in a test). (3) Scan `lib.rs` too, and match `civcraft_x as`. For the clippy guard, add a desktop-gated test that names `civcraft_sim::review::{ReviewFixture, ReviewState}`, so a rename fails to compile next to a comment pointing at clippy.toml.

**Verifier.** Verified in src/layering_tests.rs. `WORKSPACE_CRATE_PREFIXES` maps `civcraft_sim::` to the single layer 'sim' (:300-308). The prefix match skips anything preceded by ':' (:329/:365 logic), so a leading `::civcraft_sim::` path is missed. `top` for a crate's lib.rs is 'lib', which is not in `known`, so it is skipped at the `!known.contains(top)` check. civcraft-mapgen's 53-line lib.rs holds production `seeded_map` and `use civcraft_rules::{random, world}`. A `civcraft_x as y` alias would not match the `civcraft_x::` prefix. clippy.toml entries all use `allow-invalid = true`, so a rename silently turns the guard off. The gaps are real and the additions proposed are small. Med is reasonable because no drift through these gaps exists today.

#### B5

**Sim subsystem folders do not enforce any order: a flat re-export plus glob imports let anything reach anything, and back edges already exist (mobility→agents, state→unit)** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim.rs:91-174](../crates/civcraft-sim/src/sim.rs#L91), [crates/civcraft-sim/src/sim/agents.rs:6-10](../crates/civcraft-sim/src/sim/agents.rs#L6), [crates/civcraft-sim/src/sim/mobility.rs:6-10](../crates/civcraft-sim/src/sim/mobility.rs#L6), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:4](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L4), [crates/civcraft-sim/src/sim/mobility/fuel_paths.rs:4](../crates/civcraft-sim/src/sim/mobility/fuel_paths.rs#L4), [crates/civcraft-sim/src/sim/agents/exploration.rs:28](../crates/civcraft-sim/src/sim/agents/exploration.rs#L28), [crates/civcraft-sim/src/sim/agents/exploration.rs:100](../crates/civcraft-sim/src/sim/agents/exploration.rs#L100), [crates/civcraft-sim/src/sim/mobility/aviation/aircraft_ai.rs:1](../crates/civcraft-sim/src/sim/agents/aircraft_ai.rs#L1), [crates/civcraft-sim/src/sim/mobility/aviation/aircraft_ai.rs:227](../crates/civcraft-sim/src/sim/agents/aircraft_ai.rs#L227), [crates/civcraft-sim/src/sim/state/model/unit_stats.rs:23](../crates/civcraft-sim/src/sim/state/model/unit_stats.rs#L23), [crates/civcraft-sim/src/sim/state/model/units.rs:214](../crates/civcraft-sim/src/sim/state/model/units.rs#L214), [crates/civcraft-sim/src/sim/io/observation.rs:168](../crates/civcraft-sim/src/sim/io/observation.rs#L168)

**Evidence.** `sim.rs` re-exports all ~80 subsystem modules flat (`pub(in crate::sim) use agents::ai;` and so on), and each group file does `use super::*` 'so moved modules keep their `super::` paths'. 103 non-test files glob-import the sim namespace. Counting explicit cross-folder paths in non-test code: mobility→agents 7 times. The core pathfinders `normal_paths.rs:4` and `fuel_paths.rs:4` import `ExplorerQueue` and `IndexedExplorerQueue` from `agents/exploration.rs`, even though the doc comment at exploration.rs:95 calls them 'shared by ... normal path-finding searches'. `mobility/aviation/aircraft_ai.rs` (1,270 LOC, '//! AI planning for aircraft missions') builds `super::advisors::AiBuildChoice`. `state/model` calls `crate::sim::unit_rules`, `action_rules` and `native_unit_rules` 7 times, so the 'entities' folder depends on rules in `unit/`, which in turn depends on `state`.

**Why it matters.** Step 2 of SIM_SPLIT_PLAN is recorded as Done, and the folder names suggest layers, but the only enforced intra-sim rule is `agents/boundary_tests.rs` (AI world writes). Pathfinding depending on the AI folder is the clearest instance of the core→AI back edge the plan names as the blocker for any future AI cut.

**Direction.** Make two cheap moves: put `ExplorerQueue`/`IndexedExplorerQueue` into `mobility/` (they are pure priority queues), and move `aircraft_ai.rs` under `agents/` so `agents/boundary_tests.rs` scans it (SIM_SPLIT_PLAN already lists it as unscanned). After that, add a folder-level allow table to `agents/boundary_tests.rs` or a sibling test for the most important direction: `state`, `mobility` and `unit` must not name `agents` modules.

**Verifier.** Verified. agents.rs and mobility.rs both do `use super::*` with the 'moved modules keep their `super::` paths' reason. normal_paths.rs:4 imports `super::exploration::IndexedExplorerQueue` and fuel_paths.rs:4 imports `super::exploration::ExplorerQueue`, both from agents/exploration.rs (the `IndexedExplorerQueue` doc there says 'Shared by the explorer, guard, leader and normal path-finding searches'). aircraft_ai.rs (1,270 LOC, '//! AI planning for aircraft missions') returns `super::advisors::AiBuildChoice` at :227. unit_stats.rs:23 calls `crate::sim::unit_rules` and units.rs:214 calls `crate::sim::action_rules`. SIM_SPLIT_PLAN.md:320 already lists aircraft_ai as AI logic living in `mobility/`. The proposed moves are cheap and well targeted.

**Status (2026-12-10, pass 1).** Partly done on `wave4/structure`; no gameplay change (golden save and split-baseline reports unchanged).

- *Order and test.* [sim/layering_tests.rs](../crates/civcraft-sim/src/sim/layering_tests.rs) ranks the folders (state, events, unit, mobility, military, environment, finance, science, urban, politics, agents, reports, root; `io` is split into the `events` sinks and the `reports` readers). It fails on an upward named path without a `BACK_EDGES` entry, on a stale entry, on an unranked folder, and on a sim-namespace glob outside `GLOB_GROUPS`. The helpers it shares with `agents/boundary_tests.rs` moved to `sim/tests/source_scan.rs`. SIMULATION_STATE.md ("Simulation folder order") documents the order and the limit: method and field coupling through `Simulation` is invisible to a path scan.
- *Moves.* `ExplorerQueue`/`IndexedExplorerQueue` to `mobility/search_queue.rs`; `combat_rules` and `movement_rules` to `unit/`; `unit_catalog`, `unit_catalog_data`, `unit_rules` and `native_unit_rules` to `state/`; `aircraft_ai.rs` to `agents/` (its three goto-order writes now use `set_goto_order`/`cancel_goto_order`, so `agents/boundary_tests.rs` scans it with no `ALLOWED` entry). `state`, `science` and `finance` no longer glob the sim namespace.
- *Numbers.* `BACK_EDGES` went from 46 recorded edges to 34; `GLOB_GROUPS` from 11 groups to 8.
- *Deferred* (the `BACK_EDGES` reasons point here as "B5 follow-up N"): (1) end the remaining group globs one folder at a time (io, unit, military, environment, urban, mobility, politics, agents; about 830 mechanical rewrites); (2) move the shared types `Government`, `Pact`, `TreatyMap`, `Base`, `PillageTarget`, `Contamination`, `VictoryKind` and `GovernorSettings` into `state/model` with a serde-neutral check, which removes most `state`, `unit`, `mobility`, `finance`, `military` and `urban` entries; (3) move the static lookups in `unit/action_rules/unit_lookups.rs` into `state` (ends `state -> action_rules`); (4) invert `state/caches.rs` so it no longer holds the movement and research caches; (5) the AI back edges (politics AI files, `unit_lifecycle -> ferries`, `science/research -> ai_strategy`, `urban/cities/production.rs -> agents::turn`, and `environment/observed_map -> advisors::CityAdvisorMemo`, which sits in the save layout and needs its own design); (6) coupling through `Simulation` methods and fields (SIM_SPLIT_PLAN step 5).

**Status (2026-12-10, pass 2).** Follow-ups 2 and 3 done on `wave5/followups`, plus part of follow-up 1; no gameplay change (golden save `178_432` / `0x2a0a_1d11_7204_dd8f` unchanged, split-baseline reports identical).

- *Follow-up 3.* `unit_lookups.rs` moved to [state/unit_lookups.rs](../crates/civcraft-sim/src/sim/state/unit_lookups.rs); `action_rules` re-exports the functions its callers use, so the ~55 `action_rules::unit_*` call sites are unchanged. Unit models call `crate::sim::unit_lookups`, ending `state -> action_rules`.
- *Follow-up 2.* The eight shared types moved into `state/model`, with derives, variant and field order and the hand-written `Government` serde impls copied verbatim: `Base`, `PillageTarget`, `Contamination` (`tile_extras.rs`), `Pact`, `TreatyMap` (`relations.rs`), `Government` (`government_id.rs`, with its index-constant test; `native_record` widens to `pub(in crate::sim)`) and `VictoryKind`, `GovernorSettings` (`campaign_settings.rs`). They reach the sim namespace through the `model::*` glob. Rule-tied code stays put: `impl Base` in `unit/movement_rules.rs`, and `TreatyMap::flag` in `politics/diplomacy.rs` beside the saved `Concessions.access` bits. The scanner self-test now uses `TreatyOffer` for its politics name.
- *Follow-up 1 (part).* `unit` and `military` no longer glob the sim namespace (path-only rewrites to `crate::sim::NAME`).
- *Numbers.* `BACK_EDGES` 34 -> 11; `GLOB_GROUPS` 8 -> 6. The 11 left belong to follow-ups 4 and 5 or are documented exceptions (`environment -> culture`, `environment -> io::save`, `events -> client_views`).
- *Still deferred.* Follow-up 1 for io, environment, urban, mobility, politics and agents; 4 (invert `state/caches.rs`); 5 (AI back edges and the `CityAdvisorMemo` save layout); 6 (coupling through `Simulation`); repointing the `action_rules::unit_*` callers to `unit_lookups::` (cosmetic). The moved names are glob vocabulary, so the scanner no longer tracks them; moving one back up a folder would go unnoticed.

**Status (2026-12-10, pass 3).** Follow-ups 1 and 4 done on `wave6/integration`; no gameplay change (split-baseline reports identical to the integration head `06a66837`; the golden save is unchanged, since caches are not saved and the rest is path-only).

- *Follow-up 1.* `io`, `environment`, `urban`, `mobility`, `politics` and `agents` no longer glob the sim namespace, one commit per folder. Their modules, inline test modules included, name siblings as `super::sibling` and everything else as `crate::sim::NAME`. `GLOB_GROUPS` is now empty (6 -> 0), so no sim group globs the sim namespace, and the compiler rejects an unqualified upward name.
- *Follow-up 4.* `state/caches::QueryCaches` now holds only the entity indexes. The research memos moved to a `Simulation::research_cache` field owned by `science/research`. `MovementCache` was already a zero-sized handle to process-wide statics, so `pf_actions` and `movement` now use the unit value directly instead of reaching it through `caches`. `Simulation::clear_query_caches` replaces `caches.clear()` at load and in the cache test. This ends `state -> pf_actions` and `state -> research`.
- *Numbers.* `BACK_EDGES` 11 -> 9; `GLOB_GROUPS` 6 -> 0.
- *Still deferred.* Follow-up 5, the AI back edges: `politics -> ai_strategy`/`ai_traits` (AI files under politics), `unit -> ferries` (unit creation registers boats in the AI ferry memory), `science -> ai_strategy` (`space_research_want` in research), `urban -> agents::turn` (city production asks for AI build advice), and `environment -> advisors` (`CityAdvisorMemo` in the saved `ObservedCity` layout). None is a path-only move: each needs the AI call turned into a hook or the code moved into `agents/` with its callers, so they stay recorded. Also still deferred: follow-up 6 (coupling through `Simulation`), the documented exceptions (`environment -> culture`, `environment -> io::save`, `events -> client_views`), and repointing the `action_rules::unit_*` callers to `unit_lookups::` (cosmetic).

**Status (2026-12-12, AI interface).** Follow-up 6 (coupling through `Simulation`) is narrowed for computer-player decisions only and stays open otherwise. Rule code now asks a seat's `Brain` ([state/brains.rs](../crates/civcraft-sim/src/sim/state/brains.rs)) for them instead of calling `agents/` methods, and new agents reach the game only through `agent_api`, in their own crate. The classic AI still has full `&mut Simulation` access. See [the design](superpowers/specs/2026-12-12-ai-interface-design.md).

**Status (2026-12-11, wave 12).** Follow-up 5 done on `wave12/ai-back-edges` for four of the five AI back edges; no gameplay change (split-baseline reports identical to `ae27415c`, golden save unchanged). Every move keeps the `impl Simulation` methods and their call sites and order; only module paths and visibility changed.

- *`politics -> ai_strategy` / `ai_traits`.* The AI files moved into `agents/`: `politics/religion/ai.rs` -> [agents/religion_ai.rs](../crates/civcraft-sim/src/sim/agents/religion_ai.rs), `politics/government/advisor.rs` -> `agents/government_advisor.rs`, `politics/diplomacy/war_planning.rs` -> `agents/war_planning.rs` and `politics/diplomacy/trade_policy.rs` -> `agents/trade_policy.rs` (each with its tests). The two catalog getters that diplomacy core used from `trade_policy` (`relationship_policy`, `negotiation_policy`) are now direct `rules::native::diplomacy()` reads, and the `war_planning_game` test fixture stays in `diplomacy.rs`. The helpers these files call in politics widened from `pub(super)`/private to `pub(in crate::sim)`. `agents/boundary_tests.rs` now scans them as agents files (three `AI_FILES_OUTSIDE_AGENTS` entries removed, and `religion_ai.rs` is scanned for the first time).
- *`science -> ai_strategy`.* `select_ai_research`, `source_research_scores`, `manage_ai_research` and the test-only `next_ai_research_target` moved from `science/research.rs` to [agents/research_ai.rs](../crates/civcraft-sim/src/sim/agents/research_ai.rs). Its two `research_goal` writes go through a new rule method `set_research_goal` in research, so the AI world-write scan needs no `ALLOWED` entry.
- *`unit -> ferries`.* Unit creation calls `register_new_ai_ferry` ([agents/ferries.rs](../crates/civcraft-sim/src/sim/agents/ferries.rs)) at the same point instead of building `ferries::BoatRecord` itself. The AI turn does not pick boats up later, because that would change when a new boat is first visible to the ferry memory (and the saved memory); the remaining coupling is a `Simulation` method call (follow-up 6).
- *`urban -> agents::turn`.* `choose_ai_production_mut`, the test-only `choose_ai_production` and `ai_fallback_production` moved from `urban/cities/production.rs` to [agents/production_choice.rs](../crates/civcraft-sim/src/sim/agents/production_choice.rs); `agents::turn::build_advice` is gone (the moved code calls `ai_build_choice_mut` directly). City processing still calls `choose_ai_production_mut` on completion and capture, as a method.
- *Numbers.* `BACK_EDGES` 9 -> 4. The four left: `environment -> advisors` (below) and the documented exceptions `environment -> culture`, `environment -> io::save`, `events -> client_views`.
- *`environment -> advisors` (kept; design proposal).* `ObservedCity` (environment/observed_map.rs) holds a `CityAdvisorMemo` only so that its save record, `io/save/city_record::SavedCity`, writes the memo's seven fields in the slots they held when the memo was a `City` field. Nothing reads the observed copy. Options:
  1. *Layout twin, no format change.* Add a plain `SavedCityAdvice` struct to `io/save/city_record.rs` with the same seven fields, types and order, and use it in `SavedCity` and `ObservedCity`; `agents/advisors/city_advice.rs` converts `CityAdvisorMemo` to and from it. Bincode writes struct fields in order without framing, so the bytes are identical. Cost: one struct, two `From` impls, and a test that the two types encode to the same bytes. Save migration: none; golden save unchanged. The edge becomes `environment -> io::save`, which is already a recorded exception.
  2. *Write default slots.* Drop the field from `ObservedCity` and write `CityAdvisorMemo::default()` into the observed record. Old saves still load (the slots are read and discarded), but new save bytes differ whenever the snapshot had non-default advice, so the golden save changes. Save migration: none for reading; the golden save hash and any byte-compare tests are regenerated.
  3. *New save version without the slots.* Bump the save version, remove the seven fields from the observed record and keep a legacy reader for the old layout. Smallest saves and cleanest model, but a version bump, a legacy decode path and a new golden save. Save migration: a versioned reader, kept until old saves are dropped.
  *Recommendation:* option 1 now (it removes the edge without touching the format), and fold option 3 into the next save-version bump that happens for another reason, so the dead slots go without a version bump of their own.

**Status (2026-12-11, wave 13).** Option 1 done: `SavedCityAdvice` in [io/save/city_record.rs](../crates/civcraft-sim/src/sim/io/save/city_record.rs) holds the seven slots, `ObservedCity` stores it, and the conversions to and from `CityAdvisorMemo` live beside it in `io/save` (which sits above `agents` in `ORDER`, so `agents` never names a save type). `CityAdvisorMemo` is no longer serialized at all. The golden save is unchanged, which is the byte-for-byte check the proposal called for, and split-baseline reports match `5cadbdca`. `BACK_EDGES` 4 -> 3, leaving only the documented exceptions `environment -> culture`, `environment -> io::save` and `events -> client_views`. Option 3 (dropping the dead slots) still waits for the next save-version bump.

#### B1

**Consumer facades (`civcraft_sim::client` and `::scenario`) only control which types are visible. Every `pub fn` on `Simulation` gets through them** — severity high → **med** (partially), effort M

Locations: [crates/civcraft-sim/src/lib.rs:20](../crates/civcraft-sim/src/lib.rs#L20), [crates/civcraft-sim/src/sim.rs:135](../crates/civcraft-sim/src/sim.rs#L135), [crates/civcraft-sim/src/sim/client.rs:41](../crates/civcraft-sim/src/sim/client.rs#L41), [crates/civcraft-sim/src/sim/scenario.rs:11](../crates/civcraft-sim/src/sim/scenario.rs#L11), [crates/civcraft-sim/src/sim/client_api.rs:647](../crates/civcraft-sim/src/sim/client_api.rs#L647), [src/client/saves.rs:102](../src/client/menus/saves.rs#L102), [src/client/saves.rs:250](../src/client/menus/saves.rs#L250), [src/client/autosave.rs:27](../src/client/autosave.rs#L27), [src/desktop.rs:164](../src/desktop.rs#L164), [docs/SIMULATION_STATE.md:219-222](../docs/SIMULATION_STATE.md#L219)

**Evidence.** `lib.rs:20` does `pub use sim::*;` and `sim.rs:135` does `pub use model::*`, so the crate root re-exports Simulation, the entities, `religion`, `trace`, `observation` and `lifecycle` next to the facades. Both facades list `Simulation` itself in their shared vocabulary (`client.rs:41`, `scenario.rs:11`). As a result all inherent `pub fn`s on Simulation are callable through them: 567 distinct `pub fn` names in the crate, 129 of which the scenarios/headless crates use. Production client code holds a raw `Simulation`: `saves.rs:102` has `Details(Box<Simulation>, SaveSummary)` and calls `game.save_summary()` at `:251`; `desktop.rs:164/170/188/298/322` and `autosave.rs:27` call `Simulation::load_campaign`, `new_chosen` and `write_campaign_payload`. `ClientSimulation::review_simulation() -> &Simulation` (`client_api.rs:647`) has no cfg gate. SIMULATION_STATE.md states "only test code names `Simulation` directly".

**Why it matters.** The docs describe ClientSimulation as the narrow boundary ("does not ... call rule methods"), but the compiler does not enforce it. Any `pub fn` added to an `impl Simulation` block anywhere in the 114k-LOC crate becomes client- and scenario-visible API without review, and the layering test cannot see it (see B4).

**Direction.** Add `ClientSimulation::{new, new_chosen, load_campaign, write_campaign_payload}` plus a `SaveSummary`-only load preview for `saves.rs`, then drop `Simulation` from `client.rs`'s vocabulary list. Replace `pub use sim::*` with an explicit list of what scenarios/headless need, or simply `pub mod client; pub mod scenario; #[doc(hidden)] pub mod review;`. Fix the SIMULATION_STATE.md sentence.

**Verifier.** The cited code checks out. lib.rs:20 has `pub use sim::*`, sim.rs:135 has `pub use model::*`, and client.rs:41 and scenario.rs:11 both re-export `Simulation`. The root crate uses `civcraft_sim::client as sim` (src/lib.rs:34). saves.rs:102 holds `Details(Box<Simulation>, SaveSummary)`, saves.rs:250-251 calls `Simulation::load_campaign` and `save_summary()`, desktop.rs:164/170/188/298/322 call `Simulation::new`/`new_chosen`/`load_campaign`, and autosave.rs:27 calls `write_campaign_payload`. SIMULATION_STATE.md:221-222 ('only test code names `Simulation` directly') is stale. Two corrections lower the severity. (1) `review_simulation` (client_api.rs:647) has no cfg gate, but clippy.toml lists it in disallowed-methods ('test helper: tests only'), so it is guarded. (2) The production client names `Simulation` only to construct, load and save a campaign. It does not call rule methods. The latent exposure is real but has not caused drift, so med fits better than high. The '567 distinct pub fn' count was not verified.

#### B3

**Religion, vassal and espionage desktop views and English display text sit in rule modules, outside the `client_views` projection layer** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/politics/religion.rs:38-60](../crates/civcraft-sim/src/sim/politics/religion.rs#L38), [crates/civcraft-sim/src/sim/politics/religion.rs:342-348](../crates/civcraft-sim/src/sim/politics/religion.rs#L342), [crates/civcraft-sim/src/sim/politics/religion.rs:419-470](../crates/civcraft-sim/src/sim/politics/religion.rs#L419), [crates/civcraft-sim/src/sim/politics/religion.rs:501](../crates/civcraft-sim/src/sim/politics/religion.rs#L501), [crates/civcraft-sim/src/sim/politics/diplomacy/vassalage.rs:123-131](../crates/civcraft-sim/src/sim/politics/diplomacy/vassalage.rs#L123), [crates/civcraft-sim/src/sim/politics/diplomacy/espionage.rs:93-235](../crates/civcraft-sim/src/sim/politics/diplomacy/espionage.rs#L93), [crates/civcraft-sim/src/sim/client_api.rs:118-130](../crates/civcraft-sim/src/sim/client_api.rs#L118), [crates/civcraft-sim/src/sim/client_api.rs:372-376](../crates/civcraft-sim/src/sim/client_api.rs#L372), [src/client/government_view/religion.rs:139](../src/client/screens/government_view/religion.rs#L139), [src/client/government_view/religion.rs:185](../src/client/screens/government_view/religion.rs#L185)

**Evidence.** Behind `#[cfg(feature = "desktop")]`, religion.rs defines `FaithPolicy::description()` (a `format!("+{} culture in cities with a dominant faith; ...")` string), `city_religion_summary` returning "Religion: unavailable" / "Religion: unaligned 100%", and the `ReligionManagementView` and `CityFaithShare` view structs. `vassal_offer_label` formats "{} to {}". The espionage views live in politics/diplomacy/espionage.rs. `ClientSimulation` returns `super::religion::ReligionManagementView`, a type the `client` facade does not re-export. ARCHITECTURE_EVALUATION C1 Batch 6 says `b44ee62a` "takes the last display text out of the sim views".

**Why it matters.** There are now two homes for projections: `client_views/` and the rule modules. Desktop-only `cfg` gates are spread over 10 non-test files (client_api, client_views, presentation, economy, movement, diplomacy, espionage, religion, model, notifications). This undercuts the C1 plan to eventually move projections out, and puts wording in the engine. Religion as a feature is an owner exception; only where its UI text lives is at issue here.

**Direction.** Move `ReligionManagementView`, `CityFaithShare` and the espionage views into `client_views/` (they can keep the same `impl Simulation` access). Return data (policy enum plus numbers, the vassal kind plus the master id) and let `src/client/view_text.rs` word them, as Batch 6 did for diplomacy. Re-export the view types from `client.rs`.

**Verifier.** Verified. religion.rs:38-57 has `#[cfg(feature = "desktop")] pub fn description()` with `format!("+{} culture in cities with a dominant faith; ...")`. religion.rs:342-348 `city_religion_summary` returns "Religion: unavailable" and "Religion: unaligned 100%". religion.rs:419-424 has the desktop-gated `CityFaithShare` struct, and `public_faith_summary` returns a String. vassalage.rs:123-131 `vassal_offer_label` does `format!("{} to {}")`. espionage.rs:93-235 has the desktop-gated `EspionageRivalView`/`EspionageAssets`. client_api.rs:118-130 returns `super::religion::ReligionManagementView`, and client.rs has no religion re-export. src/client/government_view/religion.rs:139/185 renders `p.description()` and `city_religion_summary` directly. Exactly 10 non-test files carry desktop cfg gates. ARCHITECTURE_EVALUATION.md:142 says b44ee62a 'takes the last display text out of the sim views', which is stale. One small caveat: SIM_SPLIT_PLAN.md:580 records a decision against moving the views out of core, so the 'eventual move out' framing is off. Consolidating them into `client_views/` inside the crate is still a fair direction.

#### B2

**AI advisor internals are `pub` in every build, including one `&mut self` mutator, only so scenarios can call them, despite the Drive trait's documented contract** — severity med → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/drive.rs:1-7](../crates/civcraft-sim/src/sim/drive.rs#L1), [crates/civcraft-sim/src/sim/agents/advisors/advisor_production.rs:53](../crates/civcraft-sim/src/sim/agents/advisors/advisor_production.rs#L53), [crates/civcraft-sim/src/sim/agents/advisors/advisor_production.rs:102](../crates/civcraft-sim/src/sim/agents/advisors/advisor_production.rs#L102), [crates/civcraft-sim/src/sim/agents/ai_strategy.rs:41](../crates/civcraft-sim/src/sim/agents/ai_strategy.rs#L41), [crates/civcraft-sim/src/sim/agents/ai_strategy.rs:134](../crates/civcraft-sim/src/sim/agents/ai_strategy.rs#L134), [crates/civcraft-sim/src/sim/agents/advisors/advisor_gold.rs:12](../crates/civcraft-sim/src/sim/agents/advisors/advisor_gold.rs#L12), [crates/civcraft-sim/src/sim/agents/ai_economy/funding.rs:72](../crates/civcraft-sim/src/sim/agents/ai_economy/funding.rs#L72), [crates/civcraft-scenarios/src/scenarios/definitions/expansion_balance.rs:25](../crates/civcraft-scenarios/src/scenarios/definitions/expansion_balance.rs#L25), [crates/civcraft-scenarios/src/scenarios/definitions/upkeep_shock.rs:123](../crates/civcraft-scenarios/src/scenarios/definitions/upkeep_shock.rs#L123)

**Evidence.** `drive.rs` says: "Read-only queries stay `pub` on `Simulation`; only state-mutating internals belong here". Yet `pub fn cached_settlement_choice(&mut self, city, wonder_city)` (advisor_production.rs:53), which writes the advisor cache, is plain `pub` and is called from scenarios (expansion_balance.rs:25,30). Eleven non-test `pub fn`s under `agents/` are all ungated by the `scenarios` feature: `strategic_priorities`, `can_start_optional_war`, `ai_projected_income(_at_rates)`, `ai_gold_reserve`, `ai_funding_decision`, `ai_military_funding_need` and others. So they are public in desktop builds too. SIM_SPLIT_PLAN Step 5 claims "nothing was widened beyond `pub(in crate::sim)`".

**Why it matters.** This breaks the stated AI boundary (agents/ is meant to be reached through `agents::turn` plus listed rule methods). It also lets the desktop crate call AI planners that mutate caches, and it defeats the Drive trait's 'cannot reach by accident' guarantee.

**Direction.** Narrow these to `pub(in crate::sim)`. Expose read-only ones through a `#[cfg(any(test, feature = "scenarios"))]` query trait or module next to `Drive`, and move `cached_settlement_choice` onto `Drive`. Then update the SIM_SPLIT_PLAN Step 5 boundary list.

**Verifier.** The core contradiction holds for one method. `pub fn cached_settlement_choice(&mut self, ...)` (advisor_production.rs:53) mutates the advisor cache, is ungated, and is called from expansion_balance.rs:25/30/33. That violates drive.rs:4-6 ('only state-mutating internals belong here'). The other cited functions (`strategic_priorities`, `can_start_optional_war`, `ai_gold_reserve`, `ai_projected_income`, `ai_military_funding_need`, `ai_funding_decision`) are `&self` read-only queries, which drive.rs explicitly says 'stay `pub` on `Simulation`'. They are compliant with the stated contract. The SIM_SPLIT_PLAN.md:438 'nothing was widened beyond `pub(in crate::sim)`' sentence describes the world-write methods the AI may call, not AI functions exposed outward, so citing it as violated is a misreading. What remains is one misplaced mutator, so low severity.

#### B7

**Presentation data (RGB palettes) sits in the lowest layer, civcraft-rules, and the sim colours headless minimaps itself** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-rules/src/lib.rs:6](../crates/civcraft-rules/src/lib.rs#L6), [crates/civcraft-rules/src/map_palette.rs:1-35](../crates/civcraft-rules/src/map_palette.rs#L1), [crates/civcraft-sim/src/lib.rs:8-9](../crates/civcraft-sim/src/lib.rs#L8), [crates/civcraft-sim/src/sim/io/observation.rs:189](../crates/civcraft-sim/src/sim/io/observation.rs#L189), [crates/civcraft-sim/src/sim/io/observation.rs:216-229](../crates/civcraft-sim/src/sim/io/observation.rs#L216), [crates/civcraft-sim/src/sim/client_views/panels.rs:38](../crates/civcraft-sim/src/sim/client_views/panels.rs#L38), [src/layering_tests.rs:59-61](../src/layering_tests.rs#L59)

**Evidence.** civcraft-rules exports `map_palette` (PLAYER_COLORS RGB tables, '//! Graphics-independent map and civilization RGB values shared by simulation and client'). The sim resolves team palettes and writes `color: ...to_rgb8()` into `MinimapCivilization` behind the `minimap-png` feature, and the layering table allows `sim -> map_palette`.

**Why it matters.** The rules crate is otherwise pure data and logic. Colour assignment is a presentation choice made in the engine, so changing a palette rebuilds the rules crate and everything above it. This is minor and pragmatic, since headless and the client both need it and headless cannot depend on the client.

**Direction.** Have the sim emit only the palette index (`resolve_team_palette_indices` output). Let civcraft-headless and the client map index to RGB, and move `map_palette` into civcraft-headless or a tiny shared presentation module. That removes the `sim -> map_palette` edge.

**Verifier.** The evidence is accurate. crates/civcraft-rules/src/lib.rs:6 has `pub mod map_palette`, its doc reads 'Graphics-independent map and civilization RGB values shared by simulation and client', and sim lib.rs:8-9 imports it behind `minimap-png`/`desktop`. observation.rs resolves palettes and writes `.to_rgb8()` colors. The layering table lists `map_palette` as its own layer with the `sim -> map_palette` edge explicitly allowed, so the placement is a deliberate, documented choice, not a boundary violation. panels.rs:38 already returns only the palette index. The proposed move into civcraft-headless would force the client to depend on headless or to duplicate the palette. At most a low-value tidy-up.

#### B6

**The headless build of civcraft-sim silences dead-code warnings for the whole crate instead of gating desktop-only items** — severity med → **low** (partially), effort M

Locations: [crates/civcraft-sim/src/lib.rs:2](../crates/civcraft-sim/src/lib.rs#L2), [src/lib.rs:2](../src/lib.rs#L2), [crates/civcraft-sim/src/sim/politics/diplomacy.rs:36-37](../crates/civcraft-sim/src/sim/politics/diplomacy.rs#L36)

**Evidence.** `#![cfg_attr(not(feature = "desktop"), allow(dead_code))]` applies to the whole 114k-LOC crate whenever headless or scenarios builds compile without `desktop`. Desktop-only code is otherwise gated item by item (B3 lists 10 files). Example of gating drift: `diplomacy.rs:36-37` stacks `#[cfg(feature = "desktop")]` on top of `#[cfg(any(test, feature = "desktop"))]`, so the `test` arm is dead. ARCHITECTURE_EVALUATION C1 lists the attribute as a location but has no status line for it.

**Why it matters.** Engine code whose last caller was a client view, or one deleted by a refactor, is never reported in any build. Desktop builds don't report it either, because the items are `pub`. This makes the pub-surface narrowing in C2 and B1/B2 hard to verify.

**Direction.** Delete the crate-wide allow. Fix the resulting warnings by moving each item behind `#[cfg(any(test, feature = "desktop"))]`, or into `client_views/`, which is already gated. Use `#[expect(dead_code)]` with a reason on any item intentionally kept.

**Verifier.** lib.rs:2 and src/lib.rs:2 have the crate-wide `cfg_attr(not(feature="desktop"), allow(dead_code))`. diplomacy.rs:36-37 does stack `#[cfg(feature = "desktop")]` over `#[cfg(any(test, feature = "desktop"))]`, which is a real gating slip. But the claim that ARCHITECTURE_EVALUATION has 'no status line' is wrong. :152 says 'Still open: the crate-wide `allow(dead_code)` stays until the desktop-only views leave the crate', and :377 says 'C2: the crate-wide `allow(dead_code)` stays'. SIM_SPLIT_PLAN.md:580 records the owner's decision against moving the views out ('decided against (the views stay in core)'). This is a known, documented trade-off, not unnoticed drift. The direction (remove the allow and fix items one by one) is still sound, but the severity is inflated. The claim that 'desktop builds don't report it either because the items are pub' only holds for items reachable from the crate root.

**Status (2026-12-10, wave 5 follow-ups).** The `diplomacy.rs` gating slip is fixed on `wave5/followups`: the dead `#[cfg(any(test, feature = "desktop"))]` line is gone and the `EspionageAssets`/`EspionageRivalView` re-export is desktop-only, matching its only consumers (`client.rs`, `client_api.rs`). The crate-wide `allow(dead_code)` is unchanged (owner decision, SIM_SPLIT_PLAN.md).

**Checked and healthy (Boundaries & layering):**

- The real crate DAG matches the intended layering: rules and profile-schema have no workspace deps; mapgen→rules; sim→rules+profile-schema, with mapgen only as a dev-dependency; scenarios→sim/rules (+mapgen via the `scenarios` feature); headless→sim/scenarios/mapgen; tools→profile-schema only; root→headless plus desktop-optional rules/mapgen/sim. No cycles, and civcraft-tools is fully isolated from the sim.
- civcraft-rules depends only on serde and toml: no sim types, no I/O beyond compile-time `include_str!` of data/rulesets, no graphics types (map_palette aside, B7).
- Consumers actually use the facades today: every `civcraft_sim::` path outside the sim crate is `client` (via the `use civcraft_sim::client as sim` alias in src/lib.rs:34), `scenario` (the scenarios/headless lib.rs aliases) or `review` (32 uses, all in `#[cfg(test)]` code).
- No production code in the sim core (agents, mobility, urban, etc.) references `client_views`, `client_api` or `ui_review`. The only hit is a test in military/raze.rs:263.
- `client_views/` and `presentation/` contain no `format!` display strings (only client_api.rs has an Err string and a profiling log line), which confirms most of the C1 Batch 5/6 work.
- `Simulation` fields are all private and entity accessors return shared slices (`units()`, `cities()`, `players()`). The only `&mut` accessor is `trace_mut`.
- Visual events are recorded only when the client enables them (`visual_events.enabled`), use no RNG, and are capped at 256, so headless runs pay nothing for presentation.
- `agents/boundary_tests.rs` is a real, scoped enforcement of AI world writes and complements the crate-level scanner.
- The UI-review client gallery (`src/client/ui_review`) is gated by `cfg(any(test, feature = "ui-review"))`, and the sim-side fixture calls are lint-guarded.
- Layering scanner mechanics are sound for what they cover: comment and literal blanking, `#[cfg(test)]` stripping, grouped `use crate::{..}` imports, a stale-edge check (allowed_edges_are_all_in_use), and every lib.rs module must be listed.

### DRYness & duplication

| ID | Severity | Effort | Finding |
|---|---|---|---|
| [DRY-2](#dry-2) | high → **high** (confirmed) | S | Two copies of Freeciv is_safe_ocean that check different neighbor sets |
| [DRY-1](#dry-1) | high → **high** (confirmed) | M | "Can refuel here" is defined five different ways across aviation, fuel paths and combat |
| [DRY-4](#dry-4) | high → **high** (confirmed) | M | AI/PF attack-legality predicates hardcode unit lists that the combat executor reads from ruleset class flags |
| [DRY-6](#dry-6) | med → **med** (confirmed) | S | River-crossing penalty logic exists twice in movement.rs and the copies disagree |
| [DRY-3](#dry-3) | high → **med** (partially) | M | Unit-on-tile nativity is re-derived through several adapters that handle Volcano and errors differently |
| [DRY-7](#dry-7) | med → **med** (confirmed) | M | City growth and production turn counts are computed independently in the sim views, the headless observation and the desktop client |
| [DRY-5](#dry-5) | med → **low** (partially) | S | The river defense bonus is a hardcoded copy in pf_extra_class_defense, while combat reads the ruleset extra |
| [DRY-8](#dry-8) | low → **low** (partially) | S | Leftover copies of the unit power and rating formulas, plus two veteran-attack-power definitions |
| [DRY-9](#dry-9) | low → **low** (confirmed) | S | The 'air unit' predicate is spelled out inline instead of calling the existing helper |
| [DRY-10](#dry-10) | low → **low** (partially) | S | Uncached class lookups bypass the MovementRules caches in combat and paths |

#### DRY-2

**Two copies of Freeciv is_safe_ocean that check different neighbor sets** — severity high → **high** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:584](../crates/civcraft-sim/src/sim/military/combat.rs#L584), [crates/civcraft-sim/src/sim/mobility/movement.rs:638](../crates/civcraft-sim/src/sim/mobility/movement.rs#L638), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:1260](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L1260)

**Evidence.** `safe_ocean_tile` (combat.rs:584-596) checks all `eight_way_neighbors` for a non-UnsafeCoast terrain. `safe_ocean_at` (movement.rs:638-661) first filters neighbors with `.filter(|&(nx, ny)| self.movement_is_cardinal((x, y), (nx, ny)))`, which is the 6-way hex rule pinned by the test `safe_ocean_uses_ruleset_flags_and_six_way_x_wrap_neighbors`. combat.rs uses its copy in `combat_unit_can_exist_at_tile` (CoastStrict) and `unit_can_survive_at_tile` (the Coast flag).

**Why it matters.** A water tile whose only safe neighbor is one of the two non-cardinal diagonals counts as safe for existence, defense and survival checks, but unsafe for movement and pathing. Movement and survival legality can therefore disagree for the same unit on the same tile. This is a live divergence, not just a risk.

**Direction.** Delete `safe_ocean_tile` and call `self.safe_ocean_at(x, y, None)` from both combat.rs callers. Add a combat-side test that uses a diagonal-only safe neighbor.

**Verifier.** Verified. safe_ocean_tile (combat.rs:584-596) scans all eight_way_neighbors. safe_ocean_at (movement.rs:638-661) filters with movement_is_cardinal, which drops directions 2 and 6. combat.rs:537 (CoastStrict existence) and :574 (Coast survival) use the 8-way copy. This is a live divergence, and it also differs on the UnsupportedTerrain error policy.

#### DRY-1

**"Can refuel here" is defined five different ways across aviation, fuel paths and combat** — severity high → **high** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/mobility/aviation.rs:1412](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1412), [crates/civcraft-sim/src/sim/mobility/aviation.rs:1419](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1419), [crates/civcraft-sim/src/sim/mobility/aviation.rs:194](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L194), [crates/civcraft-sim/src/sim/mobility/fuel_paths.rs:196](../crates/civcraft-sim/src/sim/mobility/fuel_paths.rs#L196), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:555](../crates/civcraft-sim/src/sim/military/combat.rs#L555), [crates/civcraft-sim/src/sim/agents/ai/planning.rs:62](../crates/civcraft-sim/src/sim/agents/ai/planning.rs#L62), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:204](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L204), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:323](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L323), [crates/civcraft-sim/src/sim/mobility/aviation/aircraft_ai.rs:908](../crates/civcraft-sim/src/sim/agents/aircraft_ai.rs#L908)

**Evidence.** `refuel_site` (aviation.rs:1412) accepts an own city, or `matches!(base, Some(Base::Airstrip | Base::Airbase)) && known_by[owner]`. `aboard_refueling_transport` (aviation.rs:1419) accepts a carrier through `ruleset_transport_pair_allowed_fail_closed`. `FuelPaths::with_actions` (fuel_paths.rs:196-221) rebuilds the base set from own cities, the hardcoded Airstrip|Airbase list, and carriers through `carrier.kind.can_carry(unit.kind) && !unit.kind.can_carry(carrier.kind)`. `rebaseable_bases_in_range` (aviation.rs:202-213) uses cities, plus `ai.planning.airfields` (another hardcoded Airstrip|Airbase filter at planning.rs:62), plus `ship.kind.can_carry`. `unit_can_survive_at_tile` (combat.rs:555-567) reads the ruleset instead: `record.has_flag("Refuel")` and a case-insensitive scan of `native_to`. It also treats any city, foreign ones included, as survivable. The hardcoded base pair appears at 7 non-test sites.

**Why it matters.** The pathfinder, the AI's rebase targets, the end-of-turn fuel check and the survival rule can disagree about where an aircraft may end its turn. Two examples: a carrier pair that `can_carry` allows but the ruleset transport table rejects (or the reverse), and a ruleset change to which extras carry `Refuel`. Either one would let the planner route aircraft into tiles where they crash, or skip valid bases. This is fuel-critical behavior with no single owner.

**Direction.** Add one `Simulation::refuel_point(owner, kind, x, y, knowledge)` built on the extra's `Refuel` flag plus `MovementRules::extra_is_native_to_class`, and one `refuel_carrier(unit, carrier)` predicate. Route `refuel_site`, `aboard_refueling_transport`, FuelPaths' `mark_base` loop, `rebaseable_bases_in_range`/`airfields` and `unit_can_survive_at_tile` through them, one caller per commit, checking `air-warfare` scenario parity after each.

**Verifier.** Verified. refuel_site (aviation.rs:1412-1417) accepts an own city or a known Airstrip|Airbase. aboard_refueling_transport (1419) checks carriers with ruleset_transport_pair_allowed_fail_closed. FuelPaths (fuel_paths.rs:202-225) checks carriers with can_carry && !reverse. rebaseable_bases_in_range (aviation.rs:204-213) uses ai.planning.airfields (planning.rs:62, hardcoded) plus ship.kind.can_carry. unit_can_survive_at_tile (combat.rs:555-571) reads the Refuel flag and native_to, and returns true for any city, foreign ones included. That city case is already a live disagreement with refuel_site, which accepts own cities only. The hardcoded base pair appears at 7 non-test sites (also aviation.rs:169).

#### DRY-4

**AI/PF attack-legality predicates hardcode unit lists that the combat executor reads from ruleset class flags** — severity high → **high** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:186](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L186), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:201](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L201), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:303](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L303), [crates/civcraft-sim/src/sim/agents/offense.rs:253](../crates/civcraft-sim/src/sim/agents/offense.rs#L253), [crates/civcraft-sim/src/sim/agents/offense.rs:515](../crates/civcraft-sim/src/sim/agents/offense.rs#L515), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:409](../crates/civcraft-sim/src/sim/military/combat.rs#L409), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:383](../crates/civcraft-sim/src/sim/military/combat.rs#L383)

**Evidence.** `pf_attack_possible` (pf_actions.rs:186-188), `pf_physical_attack` (pf_actions.rs:315-316) and offense.rs:253 and :515 each decide shore attacks with `kind.is_naval() && !matches!(kind, UnitKind::Galley | UnitKind::Submarine)`. Reachability of air targets is decided by `is_aircraft()` plus hardcoded `Airstrip | Airbase` (pf_actions.rs:201-207, 320-323). The executor's `physical_attack_result` (combat.rs:409-431) instead uses the `UnitClassFlag::AttackNonNative` class flag and `only_native_attack`, and `combat_target_reachable` (combat.rs:383-406) uses `unit_can_target_class` and `extra_is_native_to_class` on the base.

**Why it matters.** This is the AI's prediction of whether an attack is legal (used by explorer danger, hunters and PF default actions) and the real legality check, kept in two separate copies. Any roster or ruleset change (a new submarine-like unit, Only_Native_Attack flags, a new airbase extra) silently desyncs them. The AI would then plan attacks the executor refuses, or ignore real threats.

**Direction.** Factor a pure `attack_physically_possible(attacker_kind, defender_kind, x, y)` from `physical_attack_result` and `combat_target_reachable`. Have `pf_attack_possible` and `pf_physical_attack` call it, keeping their PF-specific known/seen and stack wrappers, and replace the offense.rs shore checks with a `can_attack_non_native(kind)` helper over the class flags. Check `army-combat` parity.

**Verifier.** Verified. The shore check `is_naval() && !matches!(Galley|Submarine)` appears at pf_actions.rs:186-188, :315-316, offense.rs:253 and offense.rs:515. The hardcoded Airstrip|Airbase check for aircraft targets is at pf_actions.rs:203-204 and :323. The executor instead uses the AttackNonNative class flag and only_native_attack (combat.rs:417-426) and unit_can_target_class plus extra_is_native_to_class (combat.rs:383-405). The pf_actions comment says it mirrors can_attack_non_native, but the code hand-codes it. This is a real prediction-versus-executor drift risk across four or more sites.

#### DRY-6

**River-crossing penalty logic exists twice in movement.rs and the copies disagree** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/movement.rs:407](../crates/civcraft-sim/src/sim/mobility/movement.rs#L407), [crates/civcraft-sim/src/sim/mobility/movement.rs:512](../crates/civcraft-sim/src/sim/mobility/movement.rs#L512)

**Evidence.** `river_crossing_penalty_applies` (movement.rs:407-442) skips IgTer, Marines, aircraft and naval units. It detects a crossing through `river_edges & (1 << dir)` with a fallback to `source.river || dest.river`, exempts the step when both tiles have roads, the owner has Engineering and the step is not restricted, and the callers clamp `cost.max(unit.moves_left)`. `worker_route_step_cost` (movement.rs:512-524) inlines the same edge test and fallback, but has no road+Engineering exemption and no restricted check, and clamps `cost.max(campaign_move_fragments())`.

**Why it matters.** Both encode the same rule, 'crossing a river ends the move'. Worker route plans will overestimate crossings once a civ has Engineering and roads, and a later fix to edge detection has to be made twice. No comment marks the worker variant as intentional, unlike the documented `remaining_moves_after` exception in ARCHITECTURE_EVALUATION B2.

**Direction.** Extract `fn crosses_river(source: &Tile, dest: &Tile, direction: usize) -> bool` and an `engineering_road_exempt(owner, source, dest, restricted)` helper, and use both in both places. If the worker variant is meant to differ (a full-move clamp, no Engineering exemption), say so in a comment next to the shared helper.

**Verifier.** Verified. river_crossing_penalty_applies (movement.rs:407-442) has the edge test and fallback plus a road+Engineering+!restricted exemption. worker_route_step_cost (movement.rs:512-524) inlines the same edge test and fallback, with no Engineering exemption, even though `restricted` is computed just above. The clamp is to full move fragments. No comment marks the worker variant as intentional.

#### DRY-3

**Unit-on-tile nativity is re-derived through several adapters that handle Volcano and errors differently** — severity high → **med** (partially), effort M

Locations: [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:335](../crates/civcraft-sim/src/sim/military/combat.rs#L335), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:513](../crates/civcraft-sim/src/sim/military/combat.rs#L513), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:226](../crates/civcraft-sim/src/sim/military/combat.rs#L226), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:123](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L123), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:153](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L153), [crates/civcraft-sim/src/sim/mobility/movement/transports.rs:24](../crates/civcraft-sim/src/sim/mobility/movement/transports.rs#L24), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:387](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L387), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:396](../crates/civcraft-sim/src/sim/military/combat.rs#L396), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:430](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L430), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:527](../crates/civcraft-sim/src/sim/military/combat.rs#L527)

**Evidence.** `combat_unit_is_native_at` (combat.rs:335) and the `native_at` closure in `combat_unit_can_exist_at_tile` (combat.rs:513-525) are verbatim copies. Both call the uncached `movement_tile_native_to_class(...).expect(..)`, where Volcano counts as Mountains, and the defense path repeats the call at combat.rs:226. `pf_native_tile_data` (pf_actions.rs:123) calls `tile_native_to_class`, maps `UnsupportedTerrain` to false and panics on other errors. `pf_movement_native_to_class` (pf_actions.rs:153) uses the cache. `naval_city_access` (transports.rs:24-26) hand-codes Galley nativity as `Coast | Sea | Lake || tile.river`. 'Is the base native to the class' is written twice: `NormalPaths::native_base` (normal_paths.rs:387-397) and `combat_target_reachable` (combat.rs:396-405). 'A city admits BuildAnywhere classes or classes native next door' is written twice: normal_paths.rs:430-439 and combat.rs:527-533.

**Why it matters.** Every new nativity rule (extras, terrain remaps, class changes) has to be applied in 4 or more places. Some of the split is deliberate: the pf_actions.rs:140 comment says action and requirement nativity should keep rejecting Volcano. But the combat copies, the galley table and the city-admission rule have no such reason. The hand-coded galley list already ignores the ruleset Trireme `native_to` list that B3 says was made authoritative.

**Direction.** Keep exactly two public entry points, `pf_movement_native_to_class` (cached, movement semantics) and `pf_native_tile` (action semantics). Have combat.rs call the cached one. Add `Simulation::base_native_to(kind, x, y)` and `city_admits_class(...)` helpers and use them from normal_paths and combat. Replace the galley terrain list in `naval_city_access` with the cached nativity check.

**Verifier.** Confirmed: combat_unit_is_native_at (combat.rs:335-350) and the native_at closure (513-525) are verbatim copies. The defense path repeats the uncached call (combat.rs:219-228). naval_city_access hand-codes Galley nativity (transports.rs:24-26). native_base (normal_paths.rs:387-397) and combat.rs:396-405 duplicate the base-nativity check. Overstated: the city-admission 'copy' in normal_paths.rs:430-439 is PF scope logic. It adds ally masks, CITY continuation from the previous step, and scope_native_tile with safe_ocean_at and ship_safe_at, so it is not the same rule as can_exist. The combat copies use the same movement-semantics function as the cache, so no semantic divergence is shown, only an uncached duplicate. Severity should be med, not high.

**Status (2026-12-11, wave 15): `naval_city_access` fixed.** On `wave15/galley-access` it no longer hand-codes the Galley's Coast/Sea/Lake/river list: a naval kind has access when the city tile or a neighbor is native to its movement class (`pf_movement_native_to_class`, the cached movement nativity); non-naval kinds keep `is_port`. **Gameplay change (owner decision, Civ III):** the River extra is no longer native to the Trireme class, so no ship sails rivers, river-only inland cities cannot build, upgrade to or berth any ship (the Galley included), and Trireme-class ships lose the river defense bonus. Every naval kind's access now equals `is_port` on legal (land) city tiles. The combat.rs / normal_paths.rs nativity copies are still open.

**Status (2026-12-11, wave 16): done (behavior-neutral).** On `wave16/nativity` unit-on-tile nativity has two documented entry points in `mobility/pf_actions.rs`, both answered from the `MovementCache` table (invalid campaign data panics once, when the table is built): movement semantics, `pf_movement_native_to_class` / `pf_movement_native_tile` (Volcano borrows Mountains), and action semantics, `pf_native_tile` / `pf_native_tile_data` (the same table with Volcano rejected whatever its extras, matching the uncached `tile_native_to_class` that mapped `UnsupportedTerrain` to false; a new exhaustive test pins the equivalence). `combat_unit_is_native_at` is gone (its callers use `pf_movement_native_tile`); the defense path and the `combat_unit_can_exist_at_tile` closure already used the cache. Base nativity is one helper, `Simulation::base_native_to`, used by `NormalPaths` (transport start and carrier scope) and `combat_target_reachable`. The city-admission clause is one helper, `Simulation::city_admits_class(build_anywhere, x, y, native_near)`: combat existence passes plain movement nativity and ORs in the city tile's own nativity, while PF scope passes `scope_native_tile` (Coast-strict safe ocean and ship safety) and keeps its ally mask and CITY continuation outside the helper, so the two keep their deliberate differences explicit. Split-baseline reports match.

#### DRY-7

**City growth and production turn counts are computed independently in the sim views, the headless observation and the desktop client** — severity med → **med** (confirmed), effort M

Locations: [src/client/city_screen.rs:717](../src/client/screens/city_screen.rs#L717), [src/client/city_screen.rs:1034](../src/client/screens/city_screen.rs#L1034), [crates/civcraft-sim/src/sim/client_views/map.rs:229](../crates/civcraft-sim/src/sim/client_views/map.rs#L229), [crates/civcraft-sim/src/sim/client_views/map.rs:260](../crates/civcraft-sim/src/sim/client_views/map.rs#L260), [crates/civcraft-sim/src/sim/client_views/domestic.rs:61](../crates/civcraft-sim/src/sim/client_views/domestic.rs#L61), [crates/civcraft-sim/src/sim/io/observation.rs:261](../crates/civcraft-sim/src/sim/io/observation.rs#L261), [crates/civcraft-sim/src/sim/io/observation.rs:290](../crates/civcraft-sim/src/sim/io/observation.rs#L290)

**Evidence.** Growth turns are computed 3 times. map.rs:233-243 returns Blocked, `Turns(1)` when `food + surplus >= capacity`, `Turns(ceil)`, or Famine. The client computes `((growth_box - food + food_net - 1) / food_net).max(1)` (city_screen.rs:718). observation.rs:261 computes `(food_to_growth + food_surplus - 1) / food_surplus` with no `.max(1)`, so it reports 0 when the box is already full. Production turns are computed 3 times. `production_turns` (domestic.rs:61-73) returns None for Convert genus. map.rs:260-271 adds Great Wonder availability and a 999 cap. The client's build menu (city_screen.rs:1034-1041) does its own `(missing + shield_net - 1) / shield_net` with `missing.max(1)` and ignores Convert.

**Why it matters.** These are the same game facts shown in three places: city banner, city screen and headless analytics. They already disagree at the edges: a full growth box shows 0 in headless versus 1 in the UI, Coinage gets a turn count in the client menu, and the 999 cap applies only on the map. The client copy also moves rule math out of the sim, against the C4 direction in the architecture doc.

**Direction.** Add `Simulation::city_growth_turns(city, &forecast) -> CityGrowth` and one `production_turns_for(city, production, shields)`. Use them in map.rs, domestic.rs and observation.rs, and put a per-choice `turns` on `CityManagerView` and its build choices so city_screen.rs stops dividing.

**Verifier.** Verified. The client computes growth turns at city_screen.rs:717-719 with .max(1), and computes build-menu turns per choice at city_screen.rs:1034-1041 with no Convert handling. map.rs:233-243 handles the Blocked, Turns(1) and Famine cases, and map.rs:250-271 handles Convert, Great Wonder availability and the 999 cap. domestic.rs:61-73 is another production-turns implementation. observation.rs:261-262 has no max(1), so a full box gives 0. The edge-case disagreements are real.

#### DRY-5

**The river defense bonus is a hardcoded copy in pf_extra_class_defense, while combat reads the ruleset extra** — severity med → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:290](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L290), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:266](../crates/civcraft-sim/src/sim/military/combat.rs#L266), [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:617](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L617), [crates/civcraft-sim/src/sim/agents/exploration.rs:340](../crates/civcraft-sim/src/sim/agents/exploration.rs#L340), [crates/civcraft-sim/src/sim/agents/exploration.rs:559](../crates/civcraft-sim/src/sim/agents/exploration.rs#L559)

**Evidence.** `pf_extra_class_defense` returns a literal `25` when `tile.river && ((!naval && !aircraft && !big_land) || kind == UnitKind::Galley)`. Combat's `defense_power_with_attacker` instead calls `movement_rules.extra_class_defense_bonus("River", defender_class)`, which reads `defense_bonus: 25` and `native_to: [Land, Small Land, Merchant, Trireme]` from the River extra in civcraft-rules extras.rs:122.

**Why it matters.** The explorer danger estimates (exploration.rs:340, 559) and the real combat defense use different definitions of which classes get the river bonus, and how much. The hand-written class expression is an approximation of the ruleset `native_to` list (Galley versus the whole Trireme class, the Merchant class) and will not follow ruleset edits.

**Direction.** Implement `pf_extra_class_defense` as `if tile.river { MovementRules::campaign().extra_class_defense_bonus("River", MovementRules::campaign_unit_class(kind)) } else { 0 }`. Keep exploration.rs's deliberate integer-division quirk at the call site.

**Verifier.** The duplication is real. pf_actions.rs:290-301 returns a literal 25 from a hand-written class expression, while combat.rs:266-272 reads extra_class_defense_bonus("River"). The rule is extras.rs:122 under civcraft-rules/src/rules/engine_rules/, not the cited extras.rs path. No current divergence is shown: the hand-written expression probably matches Land, Small Land, Merchant and Trireme for today's roster. The consumers (exploration.rs:340, 559) are heuristic danger estimates, so impact is low.

#### DRY-8

**Leftover copies of the unit power and rating formulas, plus two veteran-attack-power definitions** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs:821](../crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs#L821), [crates/civcraft-sim/src/sim/agents/advisors.rs:25](../crates/civcraft-sim/src/sim/agents/advisors.rs#L25), [crates/civcraft-sim/src/sim/military/combat_rules.rs:18](../crates/civcraft-sim/src/sim/unit/combat_rules.rs#L18), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:89](../crates/civcraft-sim/src/sim/military/combat.rs#L89), [crates/civcraft-sim/src/sim/unit/veterancy.rs:87](../crates/civcraft-sim/src/sim/unit/veterancy.rs#L87)

**Evidence.** advisor_threats.rs:821-824 computes `percent_of(POWER_FACTOR * stats.attack, unit.veteran_power()) * unit.hp * stats.firepower / ADVISOR_POWER_DIVIDER`, where `ADVISOR_POWER_DIVIDER = POWER_FACTOR * 3`. That is exactly `unit_rating(unit.veteran_attack_power(), hp, firepower)`. Separately, `Simulation::attack_power` (combat.rs:89-95) uses `kind.attack_strength()` (with the CruiseMissile override), while `Unit::veteran_attack_power` (veterancy.rs:87) uses `kind.stats().attack`, and `city_attacker_odds` uses the latter.

**Why it matters.** ARCHITECTURE_EVALUATION B5 records these copies as all replaced. The remaining one keeps a second divisor constant alive. The two veteran-power definitions differ for CruiseMissile, so AI odds and real combat diverge for that unit.

**Direction.** Replace the inline expression with `unit_rating(unit.veteran_attack_power(), unit.hp, stats.firepower)` and drop `ADVISOR_POWER_DIVIDER` if nothing else uses it. Make `attack_power` call `veteran_attack_power`, or document why missile strength stays combat-only.

**Verifier.** advisor_threats.rs:821-824 does inline what unit_rating(unit.veteran_attack_power(), ...) computes (same truncation order). advisor_threats.rs:672 is a second leftover copy the finding missed. ADVISOR_POWER_DIVIDER is also used at advisor_threats.rs:727 and advisor_defenders.rs:84 and :143, so it cannot be dropped. The attack_power (attack_strength, missile override) versus veteran_attack_power (stats().attack) split is confirmed (combat.rs:89-95, veterancy.rs:87-92). ARCHITECTURE_EVALUATION B5 does claim the copies were replaced, so this point holds.

**Status (2026-12-10, wave 5 follow-ups): divider unified.** Done on `wave5/followups`; no gameplay change (split-baseline reports identical). `ADVISOR_POWER_DIVIDER` is gone. `combat_rules::AI_POWER_DIVIDER` (Freeciv daiunit.h `POWER_DIVIDER`) is the one divisor, and `unit_rating` uses it. Every advisor rating calls `unit_rating`: threat danger, the arrival rating, the garrison rating (a BadCityDefender's halving moves after the divide, which is exact for non-negative integers) and the defender-versus rating. `defender_desire` and guards.rs `danger *= POWER_DIVIDER` name the constant. `ai_code_rates_units_through_the_shared_unit_rating` (agents/boundary_tests.rs) keeps local divisors out of AI code.

**Status (2026-12-10, wave 5 follow-ups): one attack power.** `Unit::veteran_attack_power` now uses `UnitKind::attack_strength` (a Cruise Missile's bombard strength 16 instead of its PRTO attack 0), and `Simulation::attack_power` delegates to it, so AI estimates see enemy Cruise Missiles (`ai_attack_power_matches_combat_and_sees_cruise_missiles`). The split-baseline reports and the whole seed-42 scenario suite are identical to 8743ecfa: no run fields a Cruise Missile near an AI city.

#### DRY-9

**The 'air unit' predicate is spelled out inline instead of calling the existing helper** — severity low → **low** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/state/model/units.rs:268](../crates/civcraft-sim/src/sim/state/model/units.rs#L268), [crates/civcraft-sim/src/sim/unit/action_rules/unit_lookups.rs:43](../crates/civcraft-sim/src/sim/state/unit_lookups.rs#L43), [crates/civcraft-sim/src/sim/unit/action_rules/unit_lookups.rs:86](../crates/civcraft-sim/src/sim/state/unit_lookups.rs#L86), [crates/civcraft-sim/src/sim/unit/native_unit_rules.rs:104](../crates/civcraft-sim/src/sim/state/native_unit_rules.rs#L104), [crates/civcraft-sim/src/sim/mobility/movement.rs:263](../crates/civcraft-sim/src/sim/mobility/movement.rs#L263)

**Evidence.** `UnitKind::is_air_threat` is `conquests_rule().unit_type == 2 || is_missile()`. The same expression is inlined in `unit_type_fuel_capacity` (unit_lookups.rs:43), `unit_can_target_class` (unit_lookups.rs:86) and native_unit_rules.rs:104 (as `class == UnitClass::Missile`). movement.rs:263 uses the raw `unit_type == 2` for its move rate.

**Why it matters.** This is one concept, 'Civ III air-type unit', which drives fuel, targetability, the Unreachable/aerial class flags and move rate. A roster quirk such as a missile with a different unit_type would need four edits. Low impact today because they are all derived from the same field.

**Direction.** Rename `is_air_threat` to something neutral like `is_air_type` and call it from unit_lookups.rs and native_unit_rules.rs. Give movement.rs:263 a named helper if the 'unit_type == 2 without missiles' distinction is intended.

**Verifier.** Verified. is_air_threat (units.rs:267-269) is `unit_type == 2 || is_missile()`. The same expression is inlined at unit_lookups.rs:43 and :86. native_unit_rules.rs:104 uses class == Missile, and movement.rs:263 uses raw unit_type == 2. These are all derived from the same field, so low is right.

#### DRY-10

**Uncached class lookups bypass the MovementRules caches in combat and paths** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:207](../crates/civcraft-sim/src/sim/military/combat.rs#L207), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:336](../crates/civcraft-sim/src/sim/military/combat.rs#L336), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:398](../crates/civcraft-sim/src/sim/military/combat.rs#L398), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:508](../crates/civcraft-sim/src/sim/military/combat.rs#L508), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:391](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L391), [crates/civcraft-sim/src/sim/mobility/pf_actions.rs:146](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs#L146), [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:32](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L32)

**Evidence.** Six call sites repeat `MovementRules::campaign().unit_class_for_kind(kind).expect("campaign C2C3 ... class ...")`, and combat.rs:211 and :512 then call `unit_class_movement_data(class)`, which rebuilds `UnitClassMovementData` (including a `String` rule_name) on every call. Cached `campaign_unit_class(kind)` and `campaign_class_data(class)` already exist at movement_rules.rs:32-56 and are used elsewhere.

**Why it matters.** There are two ways to get the same fact, each with its own expect message. The uncached one sits in hot paths: `defense_power_with_attacker` runs for every defender ranking. The class-level data also skips `.with_unit(kind)`, a trap for anyone who later reads `can_occupy_city` from it.

**Direction.** Replace these with `MovementRules::campaign_unit_class(kind)` / `campaign_class_data(class)` (or `campaign_unit_movement_data(kind)` where per-unit data is needed), and consider making `unit_class_movement_data` `#[cfg(test)]`.

**Verifier.** Uncached unit_class_for_kind plus unit_class_movement_data is used at combat.rs:208-211, 336-338, 398-400, 508-512 and normal_paths.rs:391-393, while the cached campaign_unit_class and campaign_class_data exist (movement_rules.rs:32-56). The pf_actions.rs:146 citation is inside a #[cfg(test)] fn (pf_movement_native_tile), so it is not a production site. There are about five production sites, not six. The rest holds; it is a low-impact perf and consistency tidy-up.

**Checked and healthy (DRYness & duplication):**

- Per-step terrain and road movement cost: NormalPaths (pf_actions.rs:72-117), the live and observed costs (movement.rs:383) and worker routes (movement.rs:505) all go through the single `caches.movement().step_cost` over `MovementTile`. There is no second cost formula.
- Unknown-tile move cost: NormalPaths (normal_paths.rs:315) and worker routes (movement.rs:616) share `MovementRules::unknown_tile_move_cost`.
- The terminal boarding fallback and turn-boundary remaining moves are shared helpers (`terminal_boarding_cost`, `remaining_moves_after`), as B2 records. route_preview.rs and movement/routes.rs share `observed_move_cost_with_profile`.
- Cardinal-direction classification is centralized in `movement_is_cardinal` / `movement_direction_is_cardinal`, and `pf_move_is_cardinal` delegates to it.
- Save format (io/save/schema.rs) serializes the live state types directly through `Cow`, so there is no parallel DTO hierarchy to drift.
- The desktop client takes unit move-fragment formatting (unit_text.rs), best-defender choice, combat odds and path costs from the sim, and none are recomputed in src/client. Treaty symmetry and era-gate copies were removed as C4 says.
- action_rules/unit_lookups.rs is a thin adapter layer over native_unit_rules, with no duplicated tables. Unit class flags are typed (`UnitClassFlag`).
- civcraft-profile-schema is the single TurnProfile definition shared by sim, headless and tools.
- `unit_rating`, `advisor_wall_value` and the AI advisor pass guards are shared, apart from the one leftover in DRY-8.

### Organization & module structure

| ID | Severity | Effort | Finding |
|---|---|---|---|
| [ORG-2](#org-2) | med → **med** (confirmed) | S | Shared requirement and effect evaluator is nested under unit/action_rules |
| [ORG-1](#org-1) | high → **med** (partially) | M | aviation.rs holds generic bombard rules and AI bombard and ferry planning, while aviation/aircraft_ai.rs already exists for AI |
| [ORG-3](#org-3) | med → **med** (confirmed) | M | Core combat resolution lives in mobility/movement/combat.rs while military/combat_rules.rs is a 54-line settings cache |
| [ORG-4](#org-4) | med → **med** (confirmed) | M | Empty-world test fixture is copied 253 times across 80 files despite fixtures::flat_world |
| [ORG-5](#org-5) | med → **low** (partially) | S | Test placement uses five conventions, with 21 #[path] attributes, several of them redundant or redirecting |
| [ORG-6](#org-6) | low → **low** (confirmed) | S | city_manager.rs combines the CM solver with manual citizen assignment |
| [ORG-7](#org-7) | low → **low** (confirmed) | S | movement.rs combines step rules, ZOC, unit capture and goto/patrol order execution, even though it already has child modules |
| [ORG-8](#org-8) | low → **low** (confirmed) | S | client_views.rs defines every screen's view types away from the submodules that build them, including presentation event types |
| [ORG-10](#org-10) | low → **low** (confirmed) | S | client presentation.rs combines the playback timeline, sound mapping and mission drawing |
| [ORG-11](#org-11) | low → **low** (partially) | S | Workspace crates include fixtures from the root tests/fixtures with deep relative paths |
| [ORG-12](#org-12) | low → **low** (partially) | S | Binaries split between the root crate (headless_sim, report_read) and civcraft-tools |
| [ORG-9](#org-9) | low → **low** (partially) | M | The src/client/ module is flat: 76 module declarations in client.rs and 83 entries in the directory |

#### ORG-2

**Shared requirement and effect evaluator is nested under unit/action_rules** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs:1](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs#L1), [crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs:1251-1385](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs#L1251), [crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs:1405](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs#L1405), [crates/civcraft-sim/src/sim/unit/action_rules.rs:16-21](../crates/civcraft-sim/src/sim/unit/action_rules.rs#L16)

**Evidence.** requirements.rs (1,981 lines) declares itself as evaluating "ruleset requirements and effects against simulation state". SimulationRequirementContext is used by 21 files across 9 of the 11 groups (economy/ruleset.rs, trade_routes.rs, borders.rs, government.rs, research.rs, culture.rs, cities.rs, diplomacy, advisors and others), not only unit actions. action_rules.rs re-exports it (`pub use requirements::SimulationRequirementContext`). The file holds three concepts: requirement evaluation (lines 25-1250, the RequirementContext impl); effect evaluation (1251-1385: effect, effects_for_output, move_bonus, and Simulation::city_effect/player_effect); and about 580 lines of inline tests (1405-1981).

**Why it matters.** Readers cannot find the evaluator that every subsystem uses by looking under unit/action_rules. Effect evaluation is a separate concept and is hidden inside a file named "requirements". Every edit to the module shares one file with a 580-line test block.

**Direction.** Promote the module to a sibling of the groups, for example sim/state/requirements.rs or a new sim/ruleset_context.rs. Keep a `pub(in crate::sim) use` re-export in action_rules.rs so callers do not change. Split the effect half (1251-1385 plus the EffectContext impl) into its own child module, effects.rs. Move the inline tests to requirements/tests.rs, following the convention of the sibling modules.

**Verifier.** requirements.rs is 1981 lines, and line 1 reads 'Evaluates ruleset requirements and effects against simulation state'. The effect half begins with `impl SimulationRequirementContext` at 1251, which holds effect (1256), effects_for_output (1272) and move_bonus (1321). `impl Simulation` follows at 1365 with city_effect and player_effect, then `impl EffectContext` at 1377 and `mod tests` at 1405, about 576 lines. action_rules.rs:19 has `pub use requirements::SimulationRequirementContext`. 21 files reference the type, across unit, agents, mobility, environment, urban, politics, finance and science. Using it this widely from under unit/action_rules is a real discoverability cost. The fix is a cheap move.

#### ORG-1

**aviation.rs holds generic bombard rules and AI bombard and ferry planning, while aviation/aircraft_ai.rs already exists for AI** — severity high → **med** (partially), effort M

Locations: [crates/civcraft-sim/src/sim/mobility/aviation.rs:1](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1), [crates/civcraft-sim/src/sim/mobility/aviation.rs:690-913](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L690), [crates/civcraft-sim/src/sim/mobility/aviation.rs:913-1244](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L913), [crates/civcraft-sim/src/sim/mobility/aviation.rs:1244-1412](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1244), [crates/civcraft-sim/src/sim/mobility/aviation.rs:1428](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1428), [crates/civcraft-sim/src/sim/mobility/aviation.rs:1501-1861](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1501), [crates/civcraft-sim/src/sim/mobility/aviation/aircraft_ai.rs:1](../crates/civcraft-sim/src/sim/agents/aircraft_ai.rs#L1), [crates/civcraft-sim/src/sim/mobility/aviation/tests.rs:173](../crates/civcraft-sim/src/sim/mobility/aviation/tests.rs#L173), [crates/civcraft-sim/src/sim/agents/ai/unit_dispatch.rs:116-187](../crates/civcraft-sim/src/sim/agents/ai/unit_dispatch.rs#L116)

**Evidence.** aviation.rs is 2,000 lines and opens with "Aircraft, fuel, airlift, and paradrop rules". About 1,100 of those lines are bombard code: the can_*/available checks (700-867), the repeated and precision bombard entry points, and try_bombard_mode, a single 360-line function (1501-1861). These apply to ships and artillery too: the tests call `game.run_ai_bombard(&ship)` (tests.rs:173,192), and try_bombard_mode branches on `attacker.kind.is_fixed_wing_aircraft()`. The same file also holds AI planning: run_ai_bombard (913), run_ai_bombard_approach (990, which checks `player.ai`), ai_bombard_tile_value (1244, about 170 lines) and run_source_air_ferry (1428). All four are called from agents/ai/unit_dispatch.rs. Meanwhile the child module aircraft_ai.rs, whose header reads "AI planning for aircraft missions and refueling", already holds best_bombard_value_from.

**Why it matters.** This one file mixes three concepts: aircraft basing, recon and fuel; bombardment by any unit; and AI bombard and ferry heuristics. Its name hides where bombard rules live from anyone changing ship or artillery bombard. The AI half sits outside agents/ even though step 5 of the split plan made agents::turn the boundary to the AI. It is also the largest production file in the workspace, and its 3,032-line test file is the largest file overall.

**Direction.** Keep every split a textual move so the RNG order and reports stay identical, and check each with split-baseline.sh. (1) Move the AI functions (run_ai_bombard, run_ai_bombard_approach, ai_bombard_tile_value, choose_*_city_bombard_target, run_source_air_ferry) into the existing aviation/aircraft_ai.rs. (2) Move the bombard checks and try_bombard_mode into a new child module, aviation/bombard.rs (or military/bombard.rs, since non-air units use it). Inside it, split try_bombard_mode into resolve, damage and record helpers. aviation.rs then keeps rebase, recon, air superiority, AA defense and fuel restore, at about 700 lines.

**Verifier.** The evidence holds. aviation.rs is 2000 lines, and its header (line 1) reads 'Aircraft, fuel, airlift, and paradrop rules'. The bombard checks run from 690 to 899 and try_bombard_mode from 1501 to 1861. AI planning also lives here: run_ai_bombard (913) and run_ai_bombard_approach (990) both check player.ai, plus ai_bombard_tile_value (1244) and run_source_air_ferry (1428). All four are called from agents/ai/unit_dispatch.rs:116/122/187. The tests call run_ai_bombard(&ship) at tests.rs:173/192 and run_ai_bombard_approach(&gun) at :255, which confirms that bombard is not air-specific. try_bombard_mode branches on is_fixed_wing_aircraft at 1509 and 1607. aircraft_ai.rs:1 has the stated header and holds best_bombard_value_from at 446. The severity is inflated, though. This is a misplacement and a file-size problem with no demonstrated bug or drift, and no planned work is blocked: SIM_SPLIT_PLAN marks step 5 as done or measured. ARCHITECTURE_EVALUATION A2 already lists this file as oversized, so it is known debt. Med fits better than high.

#### ORG-3

**Core combat resolution lives in mobility/movement/combat.rs while military/combat_rules.rs is a 54-line settings cache** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:1](../crates/civcraft-sim/src/sim/military/combat.rs#L1), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:89-192](../crates/civcraft-sim/src/sim/military/combat.rs#L89), [crates/civcraft-sim/src/sim/mobility/movement/combat.rs:969-1289](../crates/civcraft-sim/src/sim/military/combat.rs#L969), [crates/civcraft-sim/src/sim/military/combat_rules.rs:1](../crates/civcraft-sim/src/sim/unit/combat_rules.rs#L1)

**Evidence.** combat.rs (1,533 lines, "Combat outcome calculation and the state changes caused by attacks") defines attack_power, defense_power and defense_power_against, plus fight_combat_rounds, apply_combat_damage, settle_combat_promotions and settle_combat_losses. These are the military rules that aviation, nuclear, armies, guards and the AI all read. military/combat_rules.rs only says "Cached access to the selected ruleset's combat settings". Step 2 of the split plan kept each foo.rs + foo/ pair together without renames, so combat stayed three levels deep under mobility/movement.

**Why it matters.** The military/ group misses its main concept. Someone changing combat balance has to know it lives under movement. Placing it as a child of movement also gives combat code private access to movement internals, which hides the coupling.

**Direction.** Move movement/combat.rs to military/combat.rs, using the same group re-export pattern as step 2 (`pub(in crate::sim) use`). Fix any `super::` paths that relied on movement privacy and check with split-baseline.sh. Optionally merge combat_rules.rs into the new module.

**Verifier.** mobility/movement/combat.rs:1 reads 'Combat outcome calculation and the state changes caused by attacks'. It holds attack_power at 89, defense_power at 157 and defense_power_against at 161. fight_combat_rounds is at 969, apply_combat_damage at 1105, settle_combat_promotions at 1145 and settle_combat_losses at 1204. military/combat_rules.rs is 54 lines and its header reads 'Cached access to the selected ruleset's combat settings'. movement.rs:23 declares it as a private `mod combat;`. Callers outside movement include agents/ai.rs, guards.rs, offense.rs, exploration.rs, unit/veterancy.rs and io/military_observation.rs. SIM_SPLIT_PLAN 'Step 2 layout' confirms that foo.rs + foo/ pairs moved together with no renames. One caveat is that the move is not purely textual, because combat.rs relies on super:: (movement) paths. The stated effort of M reflects that.

#### ORG-4

**Empty-world test fixture is copied 253 times across 80 files despite fixtures::flat_world** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/fixtures/world.rs:293-312](../crates/civcraft-sim/src/sim/fixtures/world.rs#L293), [crates/civcraft-sim/src/sim/mobility/fuel_paths/tests.rs:6-31](../crates/civcraft-sim/src/sim/mobility/fuel_paths/tests.rs#L6), [crates/civcraft-sim/src/sim/mobility/normal_paths/tests.rs:11-38](../crates/civcraft-sim/src/sim/mobility/normal_paths/tests.rs#L11), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:1166](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L1166), [crates/civcraft-sim/src/sim/agents/leaders/tests.rs:11-33](../crates/civcraft-sim/src/sim/agents/leaders/tests.rs#L11), [crates/civcraft-sim/src/sim/agents/leaders/tests/helpers.rs:8](../crates/civcraft-sim/src/sim/agents/leaders/tests/helpers.rs#L8), [crates/civcraft-sim/src/sim/mobility/aviation/tests.rs](../crates/civcraft-sim/src/sim/mobility/aviation/tests.rs), [crates/civcraft-sim/src/sim/mobility/movement/tests.rs](../crates/civcraft-sim/src/sim/mobility/movement/tests.rs)

**Evidence.** fixtures/world.rs:306 provides `Simulation::flat_world(terrain)` (new, clear units and cities, flatten_terrain) and is used 85 times. The sequence `Simulation::new(crate::test_support::seeded_map())` followed by `units.clear()` is still written out 253 times in 80 files: 44 in aviation/tests.rs, 39 in movement/tests.rs, 15 in cities/tests.rs, 12 in city_manager_tests.rs, and others. Near-identical `world()` helpers in fuel_paths/tests.rs, normal_paths/tests.rs, normal_paths.rs (inline) and leaders/tests.rs differ only in which tile fields they reset (road/railroad/river, base). `east_by` (an eight_way_neighbor fold with direction 2) is copied in 4 places, once as an impl method in leaders/tests/helpers.rs.

**Why it matters.** When a Tile or Simulation field is added (for example a new improvement that affects movement), each copy has to be updated separately. The copies already drift (some reset base, others reset roads or rivers), so tests that look the same use different worlds. Copied setup is also the main reason aviation/tests.rs and movement/tests.rs are 2,300 to 3,000 lines.

**Direction.** Add `Simulation::empty_grassland_world()` (flat_world(Grassland) with every tile known) and an `east_by` helper to fixtures/world.rs under #[cfg(test)]. Replace the local world() and east_by copies module by module, starting with the mobility tests. Do not switch the inline new-plus-clear sites mechanically; convert them when a test is touched.

**Verifier.** fixtures/world.rs:306 defines flat_world, and it is referenced 85 times. I counted exactly 253 places where `Simulation::new(crate::test_support::seeded_map())` is followed by units.clear(), across 80 files. By file that is 44 in aviation/tests.rs, 39 in movement/tests.rs, 15 in cities/tests.rs and 12 in city_manager_tests.rs. The world() helpers do drift. fuel_paths/tests.rs:6 resets base and hut and calls prune_unit_ai_state. The inline world() at normal_paths.rs:1166 resets base, road, railroad and river but not hut. east_by is copied at fuel_paths/tests.rs, normal_paths/tests.rs:34 and leaders/tests.rs:29, and once as a method at leaders/tests/helpers.rs:8. The suggested direction (convert sites when a test is touched) is suitably incremental.

#### ORG-5

**Test placement uses five conventions, with 21 #[path] attributes, several of them redundant or redirecting** — severity med → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/aviation.rs:1999](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L1999), [crates/civcraft-sim/src/sim/mobility/movement.rs:1865](../crates/civcraft-sim/src/sim/mobility/movement.rs#L1865), [crates/civcraft-sim/src/sim/mobility/normal_paths.rs:1158-1161](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L1158), [crates/civcraft-sim/src/sim/finance/economy.rs:514](../crates/civcraft-sim/src/sim/finance/economy.rs#L514), [crates/civcraft-sim/src/sim/finance/economy/city_manager.rs:1199](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs#L1199), [crates/civcraft-sim/src/sim/finance/economy/city_mood.rs:563](../crates/civcraft-sim/src/sim/finance/economy/city_mood.rs#L563), [crates/civcraft-sim/src/sim/agents/ai.rs:386](../crates/civcraft-sim/src/sim/agents/ai.rs#L386), [crates/civcraft-sim/src/sim/agents/ai/city_defense.rs:603](../crates/civcraft-sim/src/sim/agents/ai/city_defense.rs#L603), [crates/civcraft-sim/src/sim/politics/diplomacy.rs:43](../crates/civcraft-sim/src/sim/politics/diplomacy.rs#L43), [crates/civcraft-sim/src/sim/tests/gameplay/aviation_tests.rs](../crates/civcraft-sim/src/sim/tests/gameplay/aviation_tests.rs), [crates/civcraft-sim/src/sim/mobility/movement/sentry.rs:85](../crates/civcraft-sim/src/sim/mobility/movement/sentry.rs#L85)

**Evidence.** The crate has 245 inline `mod tests {}` blocks, 44 `mod tests;` files, 28 sibling `*_tests.rs` files, and 7 `tests/` directories. It also has 21 `#[path]` attributes. Many repeat the default path, for example `#[path = "aviation/tests.rs"] mod tests;` in aviation.rs, and the same in movement.rs, cities.rs, save.rs, research.rs, guards.rs and others. Several redirect tests away from the module they test: economy.rs:514 declares `city_manager_tests` (tests for city_manager.rs), while city_manager.rs:1199 also has an inline `trade_cache_tests`; ai.rs:386 declares hunter_tests for hunter.rs; city_mood.rs:563 points to luxury_tests.rs. normal_paths.rs has both an external `mod tests;` (1158) and an inline `selected_rules_tests` (1161). Aviation and movement tests are split between mobility/*/tests.rs and tests/gameplay/{aviation,movement}_tests.rs. ARCHITECTURE_EVALUATION A3 is marked "Done ... one module layout".

**Why it matters.** No single rule says where a module's tests live, so finding the tests for a function means grepping. layering_tests.rs classifies test code by file name (`tests`, `*_tests`), so redirected #[path] targets with arbitrary names are a fragile part of that layering check. The #[path] attributes also break the plain foo.rs + foo/ layout that A3 says is in place.

**Direction.** Pick one rule and write it in AGENTS.md. For example: inline `mod tests` under about 300 lines; otherwise `foo/tests.rs` declared from foo.rs as plain `mod tests;`; tests/gameplay/ only for tests that span subsystems. Delete the redundant #[path] attributes, which is a no-op change. Move the redirected files (city_manager_tests, hunter_tests, luxury_tests, contact_tests, city_defense_tests) under the module they test, one commit each.

**Verifier.** The core point holds. Default-path #[path] attributes are redundant: for a non-mod.rs file, `mod tests;` already resolves to foo/tests.rs. aviation.rs:1999, movement.rs:1865 and about 14 others are examples. The redirects also exist as cited: economy.rs:514 (city_manager_tests), ai.rs:386 (hunter_tests), city_mood.rs:563 (luxury_tests), city_defense.rs:603 and diplomacy.rs:43. normal_paths.rs:1158/1161 also has both an external and an inline test module. Several details are wrong. I count 20 #[path] attributes, not 21. I count about 77 `mod tests {` blocks and 39 `mod tests;` declarations, not 245 and 44. The sentry.rs:85 citation points to a test body that is not related to the claim. The fragility claim about layering_tests.rs is not supported either: is_test_file (line 100) matches stem == tests or ends_with(_tests), and every redirected target does end in _tests. A3's 'Done' status is about mod.rs layout, but the A3 title also names the 5 test conventions and a redundant #[path], so the doc is partly stale. That part of the finding is fair. This is a tidy-up, so low.

#### ORG-6

**city_manager.rs combines the CM solver with manual citizen assignment** — severity low → **low** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/finance/economy/city_manager.rs:1-896](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs#L1), [crates/civcraft-sim/src/sim/finance/economy/city_manager.rs:897-1198](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs#L897), [crates/civcraft-sim/src/sim/finance/economy/city_manager.rs:1199-1409](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs#L1199), [crates/civcraft-sim/src/sim/urban/citizens.rs:1](../crates/civcraft-sim/src/sim/urban/citizens.rs#L1)

**Evidence.** Lines 1-896 are the Freeciv-style CM lattice solver: CmLattice, CmPartial, CmTradeCache, arrange_city and city_manager_query_with_mood_profile. Lines 897-1198 are a second `impl City` and `impl Simulation` block for worker and specialist placement: tile_workers, remove_specialists, arrange_city_event_workers, arrange_ai_emergency_workers, arrange_government_workers, assign_specialist, toggle_city_tile and reconcile_city_workers. Next come about 210 lines of inline tests, while the other CM tests live in economy/city_manager_tests.rs, declared from economy.rs.

**Why it matters.** Assigning citizens on events and player toggles is a different job from the optimizer. Keeping both under one name makes the CM solver file look bigger and harder to review than it is. urban/citizens.rs ("nationality counts and population changes") has a related scope.

**Direction.** Move lines 897-1198 into a sibling module, finance/economy/worker_assignment.rs, and merge trade_cache_tests into city_manager_tests.rs (see ORG-5). The solver file drops to about 900 lines.

**Verifier.** `impl City` begins at line 897 (tile_workers, remove_specialists, remove_citizen_assignments). `impl Simulation` follows at 934, with arrange_city_event_workers, arrange_ai_emergency_workers, arrange_government_workers, assign_specialist, toggle_city_tile at 1123 and reconcile_city_workers at 1156. The inline trade_cache_tests starts at 1199, while the other CM tests live in city_manager_tests.rs, which economy.rs:514 declares. The arrange_* functions probably call the CM solver, so the seam is a caller/callee split rather than a fully separate concept. Low severity is right.

#### ORG-7

**movement.rs combines step rules, ZOC, unit capture and goto/patrol order execution, even though it already has child modules** — severity low → **low** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/movement.rs:1-11](../crates/civcraft-sim/src/sim/mobility/movement.rs#L1), [crates/civcraft-sim/src/sim/mobility/movement.rs:105-153](../crates/civcraft-sim/src/sim/mobility/movement.rs#L105), [crates/civcraft-sim/src/sim/mobility/movement.rs:663-897](../crates/civcraft-sim/src/sim/mobility/movement.rs#L663), [crates/civcraft-sim/src/sim/mobility/movement.rs:898-1104](../crates/civcraft-sim/src/sim/mobility/movement.rs#L898), [crates/civcraft-sim/src/sim/mobility/movement.rs:1435-1866](../crates/civcraft-sim/src/sim/mobility/movement.rs#L1435), [crates/civcraft-sim/src/sim/mobility/movement/routes.rs:1](../crates/civcraft-sim/src/sim/mobility/movement/routes.rs#L1)

**Evidence.** movement.rs is 1,866 lines, and its header says "Child modules isolate activity progress, combat consequences, path execution, and cargo handling". Path execution still lives in the parent: issue_player_goto, issue_player_goto_group, start_connect_order, start_patrol_order, continue_unit_orders (1620-1766), continue_player_gotos and follow_grid_path, about 430 lines. The parent also holds unit capture (try_capture_units, bounce_captured_unit_if_needed, can_begin_capture_units, about 200 lines), the ZOC rules (about 230 lines), and WorkerRouteZoneCache, a cache used for worker AI route planning. routes.rs is only 271 lines and does route search only.

**Why it matters.** The module doc already names these seams, but the code does not follow it, and the file is one of the two hottest files in the incremental-build measurements in the split plan.

**Direction.** Move the order and goto execution to movement/orders.rs and capture/bounce to movement/capture.rs. Optionally move ZOC to movement/zoc.rs. Each is a textual move of an `impl Simulation` block, checked with split-baseline.sh.

**Verifier.** movement.rs is 1866 lines, and its header at lines 1-7 claims that 'Child modules isolate ... path execution'. Yet issue_player_goto (1435), issue_player_goto_group (1459), start_connect_order (1568), start_patrol_order (1581), continue_unit_orders (1620), continue_player_gotos (1766) and follow_grid_path (1827) all live in the parent. Capture is also in the parent: try_capture_units at 898, bounce_captured_unit_if_needed at 985 and can_begin_capture_units at 1094. So are the ZOC rules (roughly 669-888) and WorkerRouteZoneCache (105). routes.rs is 271 lines and does route search only. The doc and the code disagree as claimed.

#### ORG-8

**client_views.rs defines every screen's view types away from the submodules that build them, including presentation event types** — severity low → **low** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/client_views.rs:10-16](../crates/civcraft-sim/src/sim/client_views.rs#L10), [crates/civcraft-sim/src/sim/client_views.rs:34-790](../crates/civcraft-sim/src/sim/client_views.rs#L34), [crates/civcraft-sim/src/sim/client_views.rs:472-640](../crates/civcraft-sim/src/sim/client_views.rs#L472), [crates/civcraft-sim/src/sim/client_views.rs:794-799](../crates/civcraft-sim/src/sim/client_views.rs#L794), [crates/civcraft-sim/src/sim/presentation/views.rs:5-8](../crates/civcraft-sim/src/sim/presentation/views.rs#L5)

**Evidence.** client_views.rs is 1,330 lines: about 760 lines of DTO definitions for all screens, then about 530 lines of inline tests. The projection code is split by screen into client_views/{city,diplomacy,map,units,...}.rs, but the types those modules return (DiplomacyMeetingView, RenderedCityView, CityManagerView and others) are all at the root. PresentationEventView, AirMissionPresentationView, CombatPresentationView and ShotPresentationView (472-640) are built only by presentation/views.rs, which imports them back with `use crate::sim::client_views::{...}`. The child `mod` declarations are split into two groups (10-16 and 794-799).

**Why it matters.** Changing one screen's view touches the shared root file and also its submodule. Presentation types depend on client_views in the reverse direction. It is a small cost, but this is the module that the client façade sends every desktop edit through.

**Direction.** Move each DTO into the submodule that builds it and keep `pub use` re-exports in client_views.rs, so the façade paths do not change. Move the four presentation view types into presentation/views.rs. Put the mod declarations in one block.

**Verifier.** client_views.rs is 1330 lines. Its mod declarations are split between lines 10-16 and 794-799. PresentationEventView is at 480, AirMissionPresentationView at 550, CombatPresentationView at 567 and ShotPresentationView at 582. presentation/views.rs:5-8 imports them back from crate::sim::client_views. The inline tests start at about 801. This is a small, real tidy-up. Moving the presentation types should be checked against the layering ALLOWED edges, but it is low risk.

#### ORG-10

**client presentation.rs combines the playback timeline, sound mapping and mission drawing** — severity low → **low** (confirmed), effort S

Locations: [src/client/presentation.rs:1-492](../src/client/presentation.rs#L1), [src/client/presentation.rs:493-719](../src/client/presentation.rs#L493), [src/client/presentation.rs:720-1265](../src/client/presentation.rs#L720), [src/client/presentation.rs:1266-1932](../src/client/presentation.rs#L1266)

**Evidence.** The file is 1,932 lines and has three seams: the Playback state machine and timing (1-492); sound_requests, which maps events to INI sound actions (493-719); and an `impl Game` drawing block (720-1265: draw_playback, draw_air_mission, draw_nuclear_mission, draw_mission_aircraft, draw_playback_actors, draw_playback_impact). About 670 lines of inline tests follow.

**Why it matters.** Timeline logic can be tested without a renderer, but the drawing code sits in the same file and adds Macroquad context to it. Sound mapping changes for a different reason (audio assets) than playback timing does.

**Direction.** Make presentation.rs a parent with presentation/sounds.rs (sound_requests and its tests) and presentation/draw.rs (the `impl Game` block). Move the tests to presentation/tests.rs.

**Verifier.** src/client/presentation.rs is 1932 lines. `impl Playback` is at 269, sound_requests at 493 and `impl Game` at 720. That block holds draw_playback, draw_air_mission (751), draw_nuclear_mission (796), draw_mission_aircraft (1063), draw_playback_actors (1123) and draw_playback_impact (1214). The tests start at 1265-1266. The three seams the finding names are accurate. ARCHITECTURE_EVALUATION A2 already lists the file as oversized.

#### ORG-11

**Workspace crates include fixtures from the root tests/fixtures with deep relative paths** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/unit/unit_rules.rs:531](../crates/civcraft-sim/src/sim/state/unit_rules.rs#L531), [crates/civcraft-sim/src/sim/agents/ai_economy/tests.rs:28](../crates/civcraft-sim/src/sim/agents/ai_economy/tests.rs#L28), [crates/civcraft-sim/src/sim/science/military_research.rs:190](../crates/civcraft-sim/src/sim/science/military_research.rs#L190), [crates/civcraft-sim/src/sim/tests.rs:499](../crates/civcraft-sim/src/sim/tests.rs#L499), [crates/civcraft-rules/src/random.rs:153](../crates/civcraft-rules/src/random.rs#L153), [crates/civcraft-mapgen/src/mapgen/tests.rs:1305](../crates/civcraft-mapgen/src/mapgen/tests.rs#L1305)

**Evidence.** Examples: `include_str!("../../../../../../tests/fixtures/freeciv_normal_tax_vectors.tsv")` and `include_str!("../../../../../tests/fixtures/unit_availability_v1.json")`. Fixtures in the root crate's tests/fixtures are used only by civcraft-rules, civcraft-mapgen and civcraft-sim. SIM_SPLIT_PLAN's step 2 notes had to add "`include_str!` fixture paths gain one `../`" for every directory move.

**Why it matters.** Each file move or regrouping, such as ORG-1 to ORG-3, silently changes these paths. The crates are also not self-contained, so each one depends on the root package layout.

**Direction.** Use `concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/...")` so the paths no longer depend on where the source file sits. Optionally move each fixture into the crate that owns it (crates/civcraft-sim/tests/fixtures, and so on).

**Verifier.** The deep relative include_str! paths exist at the cited lines: ai_economy/tests.rs:28 has six ../, unit_rules.rs:531 and military_research.rs:190 have five, sim/tests.rs:499 and mapgen/tests.rs:1305 have four, and rules random.rs:153 has three. SIM_SPLIT_PLAN:563 confirms the note '`include_str!` fixture paths gain one `../`'. One claim is wrong: the fixtures are not used only by the rules, mapgen and sim crates. The root crate also references tests/fixtures, from src/client/audio_codecs.rs and src/client/unit_sound/worker.rs. The CARGO_MANIFEST_DIR direction is sound.

#### ORG-12

**Binaries split between the root crate (headless_sim, report_read) and civcraft-tools** — severity low → **low** (partially), effort S

Locations: [Cargo.toml:25-39](../Cargo.toml#L25), [src/headless_sim.rs:1-5](../src/headless_sim.rs#L1), [src/report_read.rs:1-4](../src/report_read.rs#L1), [crates/civcraft-tools/Cargo.toml](../crates/civcraft-tools/Cargo.toml), [scripts/check-rust.sh:15](../scripts/check-rust.sh#L15)

**Evidence.** headless_sim and report_read are 4-line wrappers in the root (desktop) crate that only call `civcraft_headless::run_headless_cli` / `run_report_reader_cli`, re-exported through src/lib.rs. ramp_report and profile_diff are bins of civcraft-tools. Because the root crate's default features include `desktop`, a lean headless check needs `--no-default-features --features scenarios --bin headless_sim --bin report_read` (check-rust.sh:15). The split plan notes that configuration "broke once".

**Why it matters.** Headless tooling is defined in two places, and the main analysis binary depends on the desktop crate's feature set, so it keeps a separate CI configuration.

**Direction.** Low priority. Consider moving the two bins (and tests/headless_cli.rs) into civcraft-headless, with root-level aliases kept in AGENTS.md commands through `-p civcraft-headless`. If not, document the reason they stay at the root.

**Verifier.** The facts check out. Cargo.toml defines the headless_sim and report_read bins (about lines 31-39). They are 4- or 5-line wrappers that call civcraft::run_headless_cli and civcraft::run_report_reader_cli. ramp_report and profile_diff are bins of civcraft-tools. The rationale is weak, though. The check-rust.sh:15 line carries the comment 'Headless build: no desktop feature, so desktop-only gates must hold'. Its purpose is to verify that the root crate's own desktop cfg gates compile without the desktop feature. Moving the bins into civcraft-headless would not remove the need for some no-default-features check of the root lib. So the claim that the separate CI configuration exists only because of where the bins live is overstated. Documenting the reason they stay at the root is the more accurate action.

#### ORG-9

**The src/client/ module is flat: 76 module declarations in client.rs and 83 entries in the directory** — severity low → **low** (partially), effort M

Locations: [src/client.rs:15-110](../src/client.rs#L15), `src/client/`, [docs/ARCHITECTURE_EVALUATION.md:69](../docs/ARCHITECTURE_EVALUATION.md#L69)

**Evidence.** client.rs declares 76 sibling modules directly: audio (audio, audio_assets, audio_codecs, amb, unit_sound, unit_media), map rendering (map_view, map_layers, map_overlays, fog, rivers, routes, diamond_geometry, diamond_projection), advisor lists (city_list, culture_list, foreign_list, trade_list, unit_list, advisor_tabs), and screens (city_screen, diplomacy_screen, research_view, spaceship_view, government_view, espionage_view, ...). Only hud/, world/, tileset/, diplomacy_screen/, government_view/ and unit_sound/ are grouped. ARCHITECTURE_EVALUATION A2 says "`src/client/` sprawl unchanged".

**Why it matters.** This is the same problem that step 2 fixed for sim/ (110 files down to 26 at the root). Without groups, ownership of related screens is hard to see, and every client module is visible to every other through `super::`.

**Direction.** Use the step 2 recipe on the client: group modules such as audio/, map/, screens/, advisors/ and media/, use `git mv` with re-exports from client.rs so `super::` paths keep resolving, and make one commit per group.

**Verifier.** The flat sprawl is real. client.rs declares 75 modules (not 76), from line 15 to 110, and src/client has 83 entries. ARCHITECTURE_EVALUATION:69 says the 'src/client/ sprawl [is] unchanged'. The list of grouped modules is wrong, though: audio/ and ui_review/ directories already exist. The finding also misses that the doc is stale. A2 says the client layer 'stays at the root until step 3', but SIM_SPLIT_PLAN:19 now marks step 3 as 'Not done, not planned', so no planned step will ever regroup the client. That makes the direction reasonable, but low is still the right severity.

**Status (2026-12-10, pass 1).** Partly done on `wave4/structure`: reports/, advisors/, maps/, sound/ and menus/ hold 36 of the 75 modules (`map` and `audio` were not usable as group names, so the groups are `maps` and `sound`). client.rs now declares 44 modules. screens/ and resources/ are deferred to pass 2; see ARCHITECTURE_EVALUATION A2.

**Status (2026-12-10, pass 2).** Done on `wave5/followups` for the grouping this finding asks for. screens/ (14 modules, including the diplomacy_screen/ and government_view/ children) and resources/ (11 modules, including tileset/ and its 13 children) moved with the same recipe, one commit each. city_screen's inline `mod icon` keeps its `pub(super)`. client.rs now declares 21 modules (14 flat plus 7 groups) and src/client/ has 31 entries (was 83). Lib test counts are unchanged (271/295/271/295 for default, desktop-audio, ui-review, desktop-audio+ui-review); only the test path prefixes changed. Still deferred: narrowing group-internal items to `pub(in crate::client::<group>)`, dropping the client.rs re-exports by rewriting callers, and grouping the flat Game controller modules (not asked for here). The links in this dated snapshot still name the pre-move paths.

**Status (2026-12-10, wave 6).** `wonder_splash`, added at the client root after pass 2, moved into screens/ with the same recipe (`wave6/scenarios`); its wonder-splash tests are unchanged apart from the path prefix.

**Checked and healthy (Organization & module structure):**

- No mod.rs files remain. Every module uses the foo.rs + foo/ layout (except the #[path] issue in ORG-5).
- The sim/ group folders (state, environment, mobility, unit, military, urban, finance, politics, science, agents, io) match the 'Step 2 layout' table in SIM_SPLIT_PLAN.md. Group files are thin (13-28 lines) and contain only wiring.
- The façade modules at the sim root (client.rs, scenario.rs, review.rs, drive.rs, headless.rs) each say in their module doc who may import them and why. lib.rs is minimal.
- movement_rules.rs (1,802 lines) is one cohesive concept, the ruleset-to-Civ III movement crosswalk. Its size is about 1,050 production lines plus about 750 lines of tests, and it needs no split beyond moving its tests out.
- client_views/ is already split per screen (city, diplomacy, map, units, standings, trade, ...), and none of the submodules is oversized.
- civcraft-profile-schema (52 lines) and civcraft-tools (485 lines) are small and focused. The civcraft-scenarios crate has a clean catalog.rs + definitions/ layout, and its trait helpers are not duplicated.
- src/layering_tests.rs registers every workspace crate as a layer and scans civcraft_* imports. The ALLOWED table matches the crate dependency graph.
- The sim fixtures module (WorldBuilder, TilePreset, flat_world, campaign fixtures) is a good shared base. It is under-used rather than missing (ORG-4).
- Client Game decomposition (game_state.rs groups) is done, as CLIENT_GAME_PLAN.md and ARCHITECTURE_EVALUATION A1 describe.

### Abstractions & data modeling

| ID | Severity | Effort | Finding |
|---|---|---|---|
| [AD-1](#ad-1) | high → **med** (partially) | S | Combat promotion updates only veteran_level; the displayed and HP-bearing veteran rank goes stale |
| [AD-2](#ad-2) | med → **med** (confirmed) | S | Freeciv terrain-control thresholds are bare i32 and get three different unit interpretations in one function |
| [AD-7](#ad-7) | med → **med** (confirmed) | S | City removal is hand-rolled in three places with diverging cleanup |
| [AD-9](#ad-9) | med → **med** (confirmed) | S | Positional arrays carry tax/lux/science, specialists and output kinds with magic indices |
| [AD-3](#ad-3) | med → **med** (partially) | M | Ruleset action names are stringly typed, and typos are silently treated as 'not available' |
| [AD-6](#ad-6) | med → **med** (confirmed) | M | Slot 0 hard-coded as 'the human' is conflated with Player.ai |
| [AD-8](#ad-8) | med → **med** (confirmed) | M | Human-only view state is stored on the shared world Tile, duplicating known_by[HUMAN] |
| [AD-5](#ad-5) | med → **med** (confirmed) | L | Entity IDs, row indices and player slots are interchangeable raw integers |
| [AD-10](#ad-10) | med → **low** (partially) | S | Global-constant coordinate helpers sit beside per-campaign MapWrap, and native/map coordinates share the same (i32, i32) |
| [AD-11](#ad-11) | low → **low** (partially) | S | ID counters are public fields bumped by hand, and create_city returns the name instead of the ID |
| [AD-12](#ad-12) | low → **low** (partially) | S | City entity carries AI advisor memoization fields next to domain state |
| [AD-4](#ad-4) | med → **low** (partially) | M | Terrain flags and terrain-change results are &'static str and get re-parsed in several places |

#### AD-1

**Combat promotion updates only veteran_level; the displayed and HP-bearing veteran rank goes stale** — severity high → **med** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/state/model/entities.rs:83-86](../crates/civcraft-sim/src/sim/state/model/entities.rs#L83), [crates/civcraft-sim/src/sim/unit/veterancy.rs:78-79](../crates/civcraft-sim/src/sim/unit/veterancy.rs#L78), [crates/civcraft-sim/src/sim/unit/veterancy.rs:181-187](../crates/civcraft-sim/src/sim/unit/veterancy.rs#L181), [crates/civcraft-sim/src/sim/state/model/entities.rs:164-170](../crates/civcraft-sim/src/sim/state/model/entities.rs#L164), [crates/civcraft-sim/src/sim/urban/cities/production.rs:363-364](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L363), [crates/civcraft-sim/src/sim/client_views/units.rs:307](../crates/civcraft-sim/src/sim/client_views/units.rs#L307)

**Evidence.** Unit has two parallel usize experience fields: `veteran` ("Civ III experience rank retained for source HP and display behavior") and `veteran_level` ("Freeciv ruleset veterancy level used for campaign mechanics"). City production sets both together (production.rs:363-364). The promotion path sets only `self.units[index].veteran_level = promoted_level` (veterancy.rs:187) and announces the new level's name. `rank_name()` indexes `["conscript","regular","veteran","elite"][self.veteran.min(3)]`, and the client unit view shows that (`rank: unit.rank_name()`). `max_hit_points()` uses `hit_points_at_rank(self.veteran)`. AI estimates (offense/targeting.rs:481,587,785; aircraft_ai.rs:455) also read `.veteran`.

**Why it matters.** After a battlefield promotion, the message says "gained Veteran experience" but the unit panel still shows the old rank and HP does not change, while combat power (veteran_power uses veteran_level) does. Two unlinked integers model one concept, and only some writers update both.

**Direction.** Make one field the source of truth. For example, derive the Civ III rank from `veteran_level` through the selected veteran system, or add a `Unit::promote(level)` / `set_experience(rank, level)` setter that every writer (production, promotion, Great Leader, draft, upgrades) goes through. Then make the raw fields private to the model module.

**Verifier.** Verified. veterancy.rs:187 writes only `self.units[index].veteran_level = promoted_level` and the event names the Freeciv level. rank_name() (veterancy.rs:78-79) indexes `self.veteran`, the client view shows it (client_views/units.rs:307), and max_hit_points uses hit_points_at_rank(self.veteran) (entities.rs:164-170). production.rs:363-364 and movement.rs:244-245 set both fields; great_leader.rs:475 and upgrades.rs:87 set only veteran_level. So the panel rank really goes stale after a battlefield promotion. Severity lowered: the field doc says Civ III `veteran` is deliberately kept for HP, so HP staying fixed may be the intended dual-system design. The user-facing harm is a display mismatch, not broken combat.

**Status (2026-12-10, wave 5 follow-ups): one rank-to-level mapping.** Done on `wave5/followups`. Wave 1 made promotions move both fields, but the two still disagreed by an offset: the veteran system is built from the Conquests experience table, so level `i` is rank `i` (0 Conscript, 1 Regular, 2 Veteran, 3 Elite), yet a new Regular stored rank 1 with level 0, a Barracks unit rank 2 with level 1, and a drafted unit rank 0 with level 0. So Regulars rolled the Conscript promotion odds (1/2), and `unit_is_elite` needed a fourth, hidden promotion after the panel already showed Elite. The rank is now the source of truth: `UnitKind::veteran_level_for_rank` (Civilopedia `#GCON_Experience`; 0 for NoVeteran kinds) is the one mapping, `Unit::set_experience_rank` is the only writer of both fields outside `Unit::new` and loading, and loading re-derives the level of older saves. `trained_veteran` (the Freeciv VeteranBuild level) is gone; a built unit's level follows `trained_rank`. Scenario fixtures set ranks only (`legacy_combat_rank` removed). **Gameplay change:** a city-built Regular promotes at 1/4, then 1/8, and is elite (Great Leader eligible) after two promotions instead of three; Barracks Veterans start at 1/8; drafted Conscripts keep 1/2; HP and display are unchanged. Golden save length unchanged (178_432), hash regenerated (0x2a0a_1d11_7204_dd8f). Headless deltas against 8743ecfa (seed 42, default turns): split-baseline seed 42/7/99 60-turn reports and nuclear-warfare identical (no promotions in those windows); army-combat changed but passes 6/6; air-warfare now passes (Germany builds counter-air); modern-combined-arms still fails `loaded_army_engaged` (Rome ends with 9 cities, was 4); combat-matrix units are now Elite (Leaders appear); air-counter-defense(-control), distant-offensive, naval-second-wave, trait-campaign and the space scenarios shifted with pass/fail status unchanged. Still open: making the two fields private to the model module, and the Harbor/Airport veteran flags (owner question).

#### AD-2

**Freeciv terrain-control thresholds are bare i32 and get three different unit interpretations in one function** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/environment/climate.rs:196-231](../crates/civcraft-sim/src/sim/environment/climate.rs#L196), [crates/civcraft-rules/src/rules/terrain_catalog.rs:77-80](../crates/civcraft-rules/src/rules/terrain_catalog.rs#L77), [crates/civcraft-sim/src/sim/environment/climate.rs:383-387](../crates/civcraft-sim/src/sim/environment/climate.rs#L383)

**Evidence.** `climate_change_allowed` converts OCEAN_RECLAIM_REQUIREMENT (30) from percent to slots: `(REQ * DIRECTION_SLOTS + 99) / 100`. It compares LAND_CHANNEL_REQUIREMENT (10) directly to a raw neighbour count: `adjacent_ocean < LAND_CHANNEL_REQUIREMENT`. It compares THAW_REQUIREMENT as `100 - frozen_neighbors < THAW_REQUIREMENT`, which is percent arithmetic applied to a count (0-8). FREEZE_REQUIREMENT is compared to the raw count. The channel test comment says the value is a neighbour count and that "an ISO tile has only six directions", but the code uses eight slots. With a count reading, the Glacier warmer_wetter -> Lake change (terrain_catalog.rs:236) can never pass, because 10 > 8.

**Why it matters.** The four constants share one Freeciv `*_requirement` vocabulary, yet nothing in their types says whether each is a percent or a count. Thaw and freeze are 0 today, so their mismatch is latent; changing those ruleset values would give wrong results silently. Whether land channelling is ever possible depends on a reading of upstream that the reclaim branch contradicts.

**Direction.** Introduce a small `Percent(i32)` newtype in civcraft-rules for ruleset percentages, with a `fraction_of_slots(slots)` helper. Type the four constants and route all four comparisons through it, or document explicitly why channel is a count. Then fix the stale six-direction comment.

**Verifier.** climate.rs:196-231 matches the description. Reclaim converts a percent to slots with `(REQ*DIRECTION_SLOTS+99)/100`. Channel compares `adjacent_ocean < LAND_CHANNEL_REQUIREMENT` (10) against a raw 0-8 count. Thaw uses `100 - frozen_neighbors` against a count. The test comment at climate.rs:383-387 claims channel is a neighbour count and that ISO has six directions, while the code iterates eight slots. In upstream Freeciv the setting is land_channel_requirement_pct, a percentage, so the Glacier->Lake channel can never pass here. That is a latent correctness bug, not just a missing type.

#### AD-7

**City removal is hand-rolled in three places with diverging cleanup** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/urban/cities.rs:289-312](../crates/civcraft-sim/src/sim/urban/cities.rs#L289), [crates/civcraft-sim/src/sim/urban/cities/production.rs:136-146](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L136), [crates/civcraft-sim/src/sim/urban/cities/production.rs:475-485](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L475)

**Evidence.** The destroy path (cities.rs:298-311) calls `religion.remove_city_religion`, `release_city_support`, `cities.remove(index)`, `preserve_city_culture_on_destruction`, the trace, clears units' `home_city`, then `city_records.forget` and the ownership rebuild. The upkeep-loss path (`remove_city_after_upkeep_population_loss`) and the famine path each repeat a subset: neither calls `remove_city_religion` or `preserve_city_culture_on_destruction`. `rebuild_city_ownership_inner` (environment/borders.rs:133-160) prunes governors, rapture and settlement targets but not `religion.cities`.

**Why it matters.** Several owners (religion, city_records, governors, culture history) key derived data by city ID, and each removal site has to remember every one. Famine-destroyed cities currently drop their culture history instead of folding it into the nation, and they leave stale `ReligionState.cities` entries that get saved.

**Direction.** Extract one `remove_city_row(city_id, reason, by_owner) -> City` that performs all owner cleanups and the trace. Have the three paths call it and keep only their path-specific steps (for example the `home_city` reset if it really differs).

**Verifier.** remove_city_because (cities.rs:289-312) calls remove_city_religion, preserve_city_culture_on_destruction and the home_city reset. remove_city_after_upkeep_population_loss (production.rs:136-146) and the famine branch (production.rs:475-485) call neither. rebuild_city_ownership_inner (borders.rs:133-160) prunes governors, rapture and ground_targets, but not religion.cities. remove_city_religion is just `self.cities.remove(&city)`, so famine or upkeep removal leaves a stale entry, and the city's culture history is dropped instead of added to the player.

#### AD-9

**Positional arrays carry tax/lux/science, specialists and output kinds with magic indices** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/state/model/entities.rs:218](../crates/civcraft-sim/src/sim/state/model/entities.rs#L218), [crates/civcraft-sim/src/sim/state/model/entities.rs:269-271](../crates/civcraft-sim/src/sim/state/model/entities.rs#L269), [crates/civcraft-sim/src/sim/state/model/entities.rs:366](../crates/civcraft-sim/src/sim/state/model/entities.rs#L366), [crates/civcraft-sim/src/sim/finance/economy.rs:99-113](../crates/civcraft-sim/src/sim/finance/economy.rs#L99), [crates/civcraft-sim/src/sim/finance/economy/city_manager.rs:425-428](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs#L425), [crates/civcraft-sim/src/sim/agents/ai_economy.rs:59-137](../crates/civcraft-sim/src/sim/agents/ai_economy.rs#L59), [crates/civcraft-sim/src/sim/io/observation.rs:269-271](../crates/civcraft-sim/src/sim/io/observation.rs#L269)

**Evidence.** `City.specialists: [i32; 3]` plus `extra_specialists: [i32; 2]` ("[policemen, civil_engineers]"). `specialist_count(index)` maps 0..=2 to the first array and 3..=4 to the second. `specialists[2]` means entertainers at more than 10 sites. `Player.rates: [i32; 3]` is indexed as `rates[0]` (science), `rates[1]` (tax) and `rates[2]` (lux) 40 times. city_manager maps output slots to rates with `5 => rates[0], 3 => rates[1], 4 => rates[2]` and reads `production[a][2]` for trade.

**Why it matters.** Each index is a convention you can only recover by reading Freeciv. Swapping tax and science, or specialist 1 and 2, compiles and changes AI tax policy or happiness without any obvious failure. The split specialist arrays exist only to keep the save layout.

**Direction.** Add `enum Specialist { Scientist, Taxman, Entertainer, Policeman, CivilEngineer }` and `enum TradeShare { Science, Tax, Lux }` with `Index` impls on the existing arrays, plus named `OutputType` constants for the six-slot output vectors. The storage and save bytes stay the same; callers stop using literals.

**Verifier.** Verified. `specialists: [i32; 3]` is at entities.rs:218, `extra_specialists: [i32; 2]` at 269-271 (doc reads "[policemen, civil_engineers]"), and `rates: [i32; 3]` at 366. specialist_count maps 0..=2 and 3..=4 (economy.rs:99-113), and city_manager.rs:425-428 has `5 => rates[0], 3 => rates[1], 4 => rates[2]`. There are 40 non-test `rates[N]` literals and 18 `specialists[2]` literals. No named Specialist enum or rate constants exist anywhere.

#### AD-3

**Ruleset action names are stringly typed, and typos are silently treated as 'not available'** — severity med → **med** (partially), effort M

Locations: [crates/civcraft-sim/src/sim/unit/action_rules.rs:135-142](../crates/civcraft-sim/src/sim/unit/action_rules.rs#L135), [crates/civcraft-sim/src/sim/unit/action_rules.rs:238-257](../crates/civcraft-sim/src/sim/unit/action_rules.rs#L238), [crates/civcraft-rules/src/rules/engine_rules/evaluator.rs:84](../crates/civcraft-rules/src/rules/engine_rules/evaluator.rs#L84), [crates/civcraft-rules/src/rules/engine_rules/evaluator.rs:109](../crates/civcraft-rules/src/rules/engine_rules/evaluator.rs#L109), [crates/civcraft-rules/src/rules/engine_rules/evaluator.rs:126](../crates/civcraft-rules/src/rules/engine_rules/evaluator.rs#L126), [crates/civcraft-sim/src/sim/unit/veterancy.rs:163-165](../crates/civcraft-sim/src/sim/unit/veterancy.rs#L163), [crates/civcraft-sim/src/sim/mobility/movement.rs:1088-1090](../crates/civcraft-sim/src/sim/mobility/movement.rs#L1088), [crates/civcraft-sim/src/sim/mobility/movement.rs:1161-1162](../crates/civcraft-sim/src/sim/mobility/movement.rs#L1161), [crates/civcraft-sim/src/sim/mobility/aviation.rs:713-718](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L713), [crates/civcraft-sim/src/sim/military/armies.rs:415-420](../crates/civcraft-sim/src/sim/military/armies.rs#L415)

**Evidence.** `action_available_for_unit(&self, actor, action: &str, ...)`. About 117 non-test call sites, with literals like "Unit Move", "Capture Units", "Gain Veterancy", "Collect Ransom" and `matches!(action, "Attack" | "Capture Units" | "Conquer City")`. An unknown name returns `Err(UnknownAction(String))` at runtime, and several callers collapse that with `.unwrap_or(false)` or `.is_ok_and(|a| a)`. `city_rule_effect` also takes `output_type: Option<&str>` and `specialist: Option<&str>` (finance/economy/ruleset.rs:233-241).

**Why it matters.** This is the same failure class Round 2 B3 fixed for unit flags: a misspelled name compiles and evaluates to false. The `flag_vocabulary!` macro and the typed `RequirementKind` already show the pattern; actions and output types are what remains.

**Direction.** Declare an `ActionId` vocabulary with the existing `flag_vocabulary!` / identifiers macro in civcraft-rules, resolve enabler `action` strings to it at load, and change the `action_available*` signatures to take `ActionId`. Keep string parsing only at the ruleset boundary. Do the same for output type (food/shield/trade/...) and specialist.

**Verifier.** The signatures do take `action: &str` (action_rules.rs:135-142, 244-257). The evaluator returns `UnknownAction(String)` for unrecognized names. Callers collapse that with `.unwrap_or(false)` (veterancy.rs:163-165, movement.rs:1088-1090) or `.is_ok_and(...)` (movement.rs:1161, aviation.rs:713-718). There is mitigation, though: the `*_fail_closed` wrappers (action_rules.rs:39-60) call report_action_evaluation_error, which does `debug_assert!(false, ...)`, so typos on those paths fail in debug and test builds. The 113 count also includes test asserts; armies.rs:415-420 is a fail_closed test. The core point still holds for the non-fail_closed call sites.

#### AD-6

**Slot 0 hard-coded as 'the human' is conflated with Player.ai** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim.rs:178-180](../crates/civcraft-sim/src/sim.rs#L178), [crates/civcraft-sim/src/sim/headless.rs:9](../crates/civcraft-sim/src/sim/headless.rs#L9), [crates/civcraft-sim/src/sim/agents/workers.rs:337](../crates/civcraft-sim/src/sim/agents/workers.rs#L337), [crates/civcraft-sim/src/sim/agents/workers.rs:348](../crates/civcraft-sim/src/sim/agents/workers.rs#L348), [crates/civcraft-sim/src/sim/urban/cities.rs:126-127](../crates/civcraft-sim/src/sim/urban/cities.rs#L126), [crates/civcraft-sim/src/sim/urban/governor_production.rs:487](../crates/civcraft-sim/src/sim/urban/governor_production.rs#L487), [crates/civcraft-sim/src/sim.rs:369-376](../crates/civcraft-sim/src/sim.rs#L369)

**Evidence.** `pub const HUMAN: usize = 0` and `BARBARIANS = MAX_CIVILIZATIONS`. There are about 155 non-test `owner == HUMAN`/`!= HUMAN` checks. Headless sets `self.players[owner].ai = true` for every slot, including 0, but branches such as workers.rs:348 (`if actor.owner == HUMAN && plan.request.is_some() { cancel_goto } else { set_goto }`) still treat slot 0 as human, so slot-0 AI workers behave differently from the other AIs. Some sites check both concepts (`if unit.owner == HUMAN { if !self.players[HUMAN].ai {`), others only one (production.rs:166 uses `.ai`). `is_campaign_civilization` encodes slot layout arithmetic (`owner < civilization_count || owner > BARBARIANS`).

**Why it matters.** 'Viewer/presentation recipient' and 'controller is AI' are different concepts that share one sentinel. Headless analytics over slot 0 are therefore biased, and every new human-specific rule has to choose which test to use.

**Direction.** Add two named predicates on Simulation, such as `is_viewer(owner)` (presentation, events, visibility) and `is_human_controlled(owner)` (`!players[owner].ai`). Migrate the `== HUMAN` sites by category, starting with the agent and automation code under agents/ and urban/. Keep the HUMAN constant only for the viewer.

**Verifier.** headless.rs:7-10 sets `.ai = true` for every campaign civilization, including slot 0. workers.rs:348 branches on `actor.owner == HUMAN && plan.request.is_some()`. Requests are generated for every owner (workers.rs:454-456), so a slot-0 AI worker cancels its goto while the other AIs set one. That is an observable headless bias. cities.rs:126-127 and governor_production.rs:487 check both concepts. There are about 187 non-test `== HUMAN`/`!= HUMAN` sites.

**Status (2026-12-10, pass 1).** Partly done on `wave4/structure`.

*Seats.* [sim/state/seats.rs](../crates/civcraft-sim/src/sim/state/seats.rs) adds five predicates on `Simulation`:

- `viewer()` is the slot the client presents and commands (always `HUMAN` today).
- `is_viewer(owner)` is for events, notifications, visual events, client views and command guards. It holds whether or not the viewer slot is AI-controlled.
- `is_human_controlled(owner)` / `is_ai_controlled(owner)` read `Player.ai`. Both are false past the player list, so they are not each other's negation.
- `is_interactive_viewer(owner)` = `is_viewer && is_human_controlled`. Sim control decisions that a person at the client makes use this, not plain `is_human_controlled`, because test fixtures set `ai = false` on every slot to mean "inert", not "human".

`HUMAN` stays as the viewer-seat constant. The desktop client and civcraft-scenarios keep using it as such.

*What moved.* The composite sites (city-founding governor, governor production and refresh, raze choice, UN vote, move visibility, disease report, game-over check, bombard eligibility) use the matching predicate. Every `== HUMAN` in agents/ and urban/, and the event and notification guards in military/, mobility/, environment/, politics/, finance/, science/ and unit/, use `is_viewer`. All of these are exact substitutions: the golden save and the split-baseline reports are unchanged. The one behavior change is workers.rs: the NULL-target city-request branch and the "end automation" branch now use `is_interactive_viewer`, matching native's `!is_ai(pplayer)` split. An all-AI slot 0 now walks to request tiles like every other AI. A ratchet test in seats.rs caps the remaining non-test owner/`HUMAN` comparisons at 69 (67 after AD-8 pass 1 folded two of them into `mark_known`, 65 after AD-8 pass 3 derived `seen` from `known_by[HUMAN]`, 12 after the AD-6 pass-2 migration was merged with that in wave6/integration).

*Deferred.*

1. Viewer visibility state (observed_map.rs `tile.seen`/`tile.visible`, borders.rs claim reveal, diplomacy/vision.rs, the visibility batches in orders.rs and combat.rs). This belongs with AD-8.
2. bombard.rs:244-268 picks slot-0 bombard targets by the viewer's `tile.visible` even when slot 0 is AI-controlled. It is a second headless bias of the same kind as the workers fix, and needs its own test and headless diff.
3. Viewer-by-nature sites, which can take a mechanical `is_viewer` swap: client_views/, presentation.rs, ui_review/, commands.rs, io/save.rs, route_preview.rs, unit order and worker-assignment command guards, the religion desktop views, the verdict rival list and the espionage shield.
4. Control decisions still keyed on slot 0: the government rate reset (marked TODO), treaty proposal and acceptance guards in offers.rs and deals.rs, borders.rs governor retention, and the production repeat-units preference (TODO, kept on `is_viewer`).
5. Widening `is_interactive_viewer` to plain `is_human_controlled` (hotseat, several human seats). This needs `Player.ai` replaced by a `ControlMode { Human, Ai, Inert }` so fixtures stop overloading `ai = false`. That is a save-format and golden change.
6. Making `viewer()` a stored field (a spectator seat), and exposing it through the `civcraft_sim::client` facade so the client can drop `HUMAN`.

**Status (2026-12-10, pass 2, `wave6/control-mode`).** Deferred items 2–5 are done; 1 stays with AD-8 and 6 stays open.

- *Control mode (item 5).* `Player.ai` is now `Player.control: ControlMode { Human, Ai, Inert }`, `pub(in crate::sim)` and read only by the seat predicates in seats.rs. `is_human_controlled` / `is_ai_controlled` are `pub` so civcraft-scenarios uses them instead of the field. Inert is neither human- nor AI-controlled. Every former `.ai` read became `is_ai_controlled`, so inert seats behave exactly as the old `ai = false` opponents. Fixtures that made every seat non-AI call `inert_opponents()` (viewer Human, the rest Inert), and `ai_control(owner, false)` makes a seat Inert. The encoded bytes of Human/Ai equal the old false/true, so the golden save did not change.
- *Viewer-by-nature (item 3).* All listed sites use `is_viewer` (or compare with `viewer()` under a mutable borrow). Exact substitutions.
- *Control decisions (item 4).* The viewer's treaty dialog (propose, demand, would-accept, asking price, city-map sharing) is answered by the computer only for a seat that is not the viewer and that no person controls (`computer_answers_for`). The repeat-units preference uses `is_interactive_viewer`. The government rate cap follows `is_human_controlled` (Freeciv `government_change`, `is_human`) and the announcement follows `is_viewer`; every selected government has MaxRates 100, so the cap never changes rates. Governor retention in borders.rs stayed on `is_viewer`: keying it on control drops a person's governor settings when the viewer seat turns AI, which the cache save round-trip tests caught (owner question below). All behaviour-neutral; split-baseline reports match.
- *Bombard bias (item 2), behaviour change.* `bombard_target_in_view` uses the viewer's sight only for the interactive viewer and `known_by` for every other seat, so an AI-controlled slot 0 aims like the other AIs. Regression test `ai_controlled_slot_zero_bombards_a_known_tile_like_other_ais`. Headless delta: only air-warfare (seed 42) changes. Slot 0 takes one more city (4 instead of 3, 12 units instead of 16, score 395 instead of 352), Germany ends at score 382 instead of 403, and the run has 4 `unlocked_role_unused_in_war` findings instead of 3. All its scenario checks pass. The 60-turn seeds, army-combat and nuclear-warfare are byte-identical.
- *Ratchet.* The non-test `owner == HUMAN` ceiling is down from 67 to 14 on the control-mode branch, and to 12 once merged with AD-8 pass 3 (wave6/integration). The remaining sites are AD-8 viewer visibility state (observed_map.rs and human_view.rs, borders.rs claim reveal, diplomacy/vision.rs, the orders.rs and combat.rs visibility batches, the ui_review render-map staging).

Still open: item 1 (with AD-8), item 6, and an owner question: should a city governor survive its seat turning AI-controlled (today yes, keyed on the viewer), or be dropped like other human-only state once seats can change control?

**Status (2026-12-10, pass 3, `wave10/viewer`): resolved; items 1 and 6 are done.** Base b7c1831b. Split-baseline reports match the base after the change, the scenario suite is unchanged (82/82 at seeds 42, 7 and 99), and the change is a refactor: in every headless run the viewer stays slot 0.

- *Stored viewer (item 6).* `viewer()` reads `Simulation.viewer`, saved in `SavedWorld.viewer`; a new campaign sets it to `HUMAN`, and load rejects a viewer that is not a campaign civilization. `set_viewer(seat)` presents another campaign seat: it drops every seat's live sight, seeds a seat presented for the first time with the border owners its observed map remembers, and refreshes visibility. The client facade has `ClientSimulation::viewer` and `set_viewer` (which also invalidates the projection caches), and `is_human_unit` now asks `is_viewer`. `HUMAN` remains only as the default seat, the initial `ControlMode::Human` assignment in `Simulation::new`, a placeholder owner for the virtual attacker in `base_defend_bonus_at`, and in test and UI-review fixtures. Every viewer-commanded site that passed `HUMAN` as the acting seat now passes `self.viewer()`: the `Command` dispatch in commands.rs (rush, draft, sell, release vassal, cancel pact or deal, found religion, declare faith, government, revolution, mobilize, rates, research), `treaty_offer`, `can_negotiate`, `propose_treaty`, `demand_treaty`, `accept_offer`, `decline_offer` and `refuse_audience` (offers.rs, whose `DiplomacyState::treaty_offer` was folded into `Simulation::treaty_offer`), the viewer's deal, pact and vassalage dialogs, the espionage and religion desktop views, the diplomacy, map and panel client views, the UN candidate list, the verdict, end-of-turn automation for the viewer's units, and the city governor refresh.
- *Viewer visibility (item 1).* The twelve remaining comparisons go through the seat API that AD-8 pass 4 added. Border claim reveal remembers the owner for the presented seat (its old `|| (viewer == HUMAN && !seen)` clause duplicated `!known_by[viewer]`). In observed_map.rs, `known_tile_for` and `observed_city_owner` ask `seat_sees(observer, ..)`, the render city sources and scoped memory sharing use `viewer()`, and map trades skip the receiver's sighted tiles with `seat_sees(receiver, ..)`. `unit_visible_to_viewer` and the combat and goto visibility batches use `is_viewer`, and the ui_review staging uses `sim.is_viewer`. These are exact substitutions, because only the viewer seat ever holds live sight.
- *Pair indexing.* Some viewer views also assumed that the viewer is the lower slot of every relation pair, or that rivals start at slot 1: the espionage rival list and shield (`spy[0]`, `military_plans_until[0]`), the diplomacy attitude (`trust[1]`), and the diplomacy and espionage rival ranges (`1..players`). They now take the viewer's side with `usize::from(viewer > other)` and skip the viewer by `is_viewer`.
- *Ratchet.* The ceiling went from 12 to 0. `no_owner_is_compared_with_human` (seats.rs) now asserts that no non-test owner comparison with `HUMAN` remains. The only exemption is the initial seat assignment in `Simulation::new`.
- *Test.* `a_non_zero_viewer_sees_and_commands_its_own_seat` (seats.rs) gives seat 1 to a person and slot 0 to the computer, then calls `set_viewer(1)`. It checks that live sight, unit visibility, displayed borders and the known-tile render follow seat 1; that Fortify and Research act for seat 1 and refuse slot 0's units; that the viewer and its sight survive a save; that a turn passes with sight staying on seat 1; and that handing the seat back restores slot 0's sight. `the_client_presents_and_commands_the_stored_viewer` (client_api.rs) covers the facade.
- *Owner policy (2026-12-10) on the parked questions, unchanged behaviour.* A city's governor settings are kept when the viewer's seat becomes AI-controlled: retention in borders.rs stays keyed on `is_viewer`. Human-to-human treaty offers stay refused: `computer_answers_for` still refuses a seat that a person controls, and there is no pending-offer flow.

Hotseat itself is not built. These per-viewer client feeds still follow whichever seat is the viewer when they are written, so switching seats does not replay them: notifications and visual events, the `built_*_for_human` and population-limit queues, `human_build_preferences`, and the order-threat memory. The desktop client still names `HUMAN` in about 40 files; it can now read `ClientSimulation::viewer()` instead. That migration was left to a client pass so that it does not collide with concurrent client work.

#### AD-8

**Human-only view state is stored on the shared world Tile, duplicating known_by[HUMAN]** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/state/model/terrain.rs:37-44](../crates/civcraft-sim/src/sim/state/model/terrain.rs#L37), [crates/civcraft-sim/src/sim/environment/observed_map.rs:541-631](../crates/civcraft-sim/src/sim/environment/observed_map.rs#L541) (refresh_visibility; line numbers as of AD-8 pass 1), [crates/civcraft-sim/src/sim.rs:12-14](../crates/civcraft-sim/src/sim.rs#L12)

**Evidence.** `Tile` carries `seen`, `visible`, `stealth_visible` and `last_seen_owner` next to `known_by: KnownBy`. `refresh_visibility` writes `tile.known_by.set(owner, true)` and, separately, `if owner == HUMAN { tile.seen = true; }` (observed_map.rs:507-510, 557-561). So `seen` is a second copy of `known_by[HUMAN]` plus the human's live-vision bits, and both are saved. Test and review code sets `tile.seen = true` without touching `known_by` (client_api.rs:846, presentation.rs:562, ui_review/*), so the two can disagree.

**Why it matters.** Derived per-viewer state cached on the authoritative tile can drift from its source. It also contradicts the module doc's claim that per-player observations are kept apart from live map state, and it hard-wires a single viewer into the world model.

**Direction.** As a first step, make `seen` a method (`tile.known_by[HUMAN]`) or assert equality in save validation. Then move `visible`, `stealth_visible` and `last_seen_owner` into `ObservedMap` or a `HumanView` owner, keyed by tile index, next to the existing `VisibilityRefresh`.

**Verifier.** Tile carries seen/visible/stealth_visible/last_seen_owner alongside known_by (terrain.rs:35-41), and none are serde-skipped. observed_map.rs:507-510 and 557-561 write `seen` separately from known_by[HUMAN]. Other production writers set `seen` directly: aviation.rs:357, borders.rs:233, nuclear.rs:590, route_preview.rs:94, client_views. The sim.rs:12-14 doc does claim that per-player observations are kept distinct from live map state. That is a real duplicated source of truth.

**Status (2026-12-10, pass 1): seam landed; storage move deferred.** Done on `wave4/structure` with byte-identical saves (golden 178_427 / 0xb208_693a_9edb_f348 unchanged) and unchanged split-baseline reports.

- [environment/observed_map/human_view.rs (since pass 4, `seat_view.rs`)](../crates/civcraft-sim/src/sim/environment/observed_map/seat_view.rs) is the one seam for human view state: `human_has_seen`, `human_sees`, `human_detects_stealth_at`, `human_last_seen_owner_at` (index and x/y forms), and the writers `clear_human_sight`, `grant_human_sight`, `mark_known`, `remember_human_owner` and `set_human_last_seen_owner`. `mark_known(index, player)` sets `known_by[player]` and, for HUMAN, `seen`; `grant_human_sight` also sets `seen`. No other production code writes `seen`.
- `Tile::memory_snapshot` / `Tile::is_memory_snapshot` (terrain.rs) hold the per-player memory copy rule (seen, not visible, no stealth sight) that observed_map.rs used to spell out three times.
- Every production reader and writer in civcraft-sim uses the seam: observed_map.rs, borders.rs, aviation.rs, bombard.rs, diplomacy/vision.rs, presentation.rs, volcanoes.rs, uprisings.rs, religion/spread.rs, zoc.rs, capture.rs, exploration.rs, routes.rs, route_preview.rs, client_views/map.rs and units.rs, fixtures/world.rs. io/save.rs keeps its raw `last_seen_owner` bounds check as the serialization owner.
- The four fields are `pub(in crate::sim)`. The root client's one reader (a ui_review test) asserts through `RenderTileView`.
- Tests: `human_seen_matches_known_by_*` (observed_map/tests.rs) check `seen == known_by[HUMAN]` and stealth-implies-sight on the golden campaign shape, a vassal sharing vision and a Recon mission; all hold. The only theoretical divergence, a BARBARIANS revealer whose vision recipients include HUMAN, cannot happen because barbarians cannot enter vassalage. `raw_human_view_fields_stay_behind_the_seam` fails if production sim code outside terrain.rs, human_view.rs and io/save.rs touches the raw fields.

**Status (2026-12-10, passes 2 and 3): resolved; view state is off `Tile`.** Done on `wave6/view-state`. Split-baseline reports (seeds 42/7/99 at 60 turns, army-combat, air-warfare, nuclear-warfare) are unchanged after each commit. There are no saves to preserve, so the save format changed directly, with no `SavedTile` mirror or legacy field.

- Pass 2: tests and sim/ui_review fixtures write the view only through fixture setters in human_view.rs (`set_human_seen`, `set_human_visible`, `set_human_stealth_visible`, their `_at` forms, `set_human_view_at`, `set_human_view_everywhere`, `set_human_last_seen_owner_at`, `clear_human_last_seen_owners`, `clear_human_view`) and read it through the seam readers. These are compiled for `test` and the `desktop` feature only.
- `grant_human_sight` now calls `mark_known(index, HUMAN)`, so sight implies knowledge by construction. The only path where `seen` used to run ahead of `known_by[HUMAN]` was a Recon mission flown by a player sharing vision with HUMAN; that tile is now known at once instead of at the next refresh. Reports unchanged.
- Pass 3: `Tile` no longer has `seen`, `visible`, `stealth_visible` or `last_seen_owner`. `observed_map::HumanView` (human_view.rs) stores per-tile `visible`, `stealth_visible` and `last_seen_owner` by tile index on `Simulation.human_view`; its fields are private to human_view.rs, so the compiler replaces the old source-scan guard. `seen` is `known_by[HUMAN]`. The view is saved as `SavedWorld.human_view` (load does not recompute sight) and validated on load: no longer than the map, owners are players, stealth implies sight. Observed tile snapshots are plain `Tile` copies, which drops the per-snapshot `last_seen_owner` nothing read and the snapshot-flag check in `valid_render_memory`.
- Golden save: 178_432 / 0x2a0a_1d11_7204_dd8f before, 176_002 / 0xc8bb_5845_c30f_8561 after (every live tile and observed snapshot drops the four fields; `SavedWorld` gains `human_view`).
- Tests: `human_view_survives_reload_and_corrupt_owners_are_rejected` (io/save/tests.rs); the observed_map invariant tests are now `human_sight_implies_known_by_*` (sight implies `known_by[HUMAN]`, stealth implies sight). The AD-6 ratchet ceiling drops to 65 (12 after the wave-6 integration with the AD-6 control-mode pass).

*Deferred.*

1. Pass 4 (optional): per-player live sight, so the HUMAN viewer hard-wired in routes, bombard targeting and presentation can be a parameter. `HumanView` is the natural place to key by viewer.

**Status (2026-12-10, pass 4, `wave10/viewer`): done.** Done together with AD-6 pass 3, on base b7c1831b. Split-baseline reports match the base.

- `HumanView` (human_view.rs) is now `SeatViews` in [environment/observed_map/seat_view.rs](../crates/civcraft-sim/src/sim/environment/observed_map/seat_view.rs). It is a `BTreeMap<seat, SeatView>` of per-tile `visible`, `stealth_visible` and `last_seen_owner`, stored on `Simulation.seat_views` and saved as `SavedWorld.seat_views`. Load validation also checks that every key is a player. Only the viewer seat holds live sight: the refresh grants it to `viewer()`, and `set_viewer` clears every seat's sight before refreshing. Remembered border owners are kept per seat. "Seen" is still `known_by[seat]`.
- The seam takes a seat: `seat_has_seen`, `seat_sees(_at)`, `seat_detects_stealth_at`, `seat_last_seen_owner_at`, `grant_seat_sight`, `remember_seat_owner`, `set_seat_last_seen_owner` and `seed_seat_view`. The `viewer_*` conveniences (`viewer_has_seen(_at)`, `viewer_sees(_at)`, `viewer_known_tile`) read the stored viewer. `clear_human_sight` is `clear_live_sight`, the fixture setters are `set_viewer_*` / `clear_viewer_*`, and `unit_visible_to_human` / `remember_visible_human_tiles` are `unit_visible_to_viewer` / `remember_visible_viewer_tiles`. Client-facing `ClientSimulation` method names (`is_human_unit`, `human_city_at_view` and the like) are unchanged, so the desktop needs no edits.
- *Routes.* `plan_route`, `search_route`, `search_grid_route`, `search_route_graph_map`, the ZOC queries (`under_foreign_control`, `enemy_zoc_controls_tile`, `zone_blocks_route`) and `allied_unit_at` take `observer: Option<usize>` instead of `observed: bool`. `observed_route_tile(observer, ..)`, `observed_move_cost_with_profile(observer, ..)`, `known_or_live_tile(observer, ..)`, `displayed_tile_owner_for(seat, ..)` and `unit_visible_to_seat(seat, ..)` replace their HUMAN-bound forms. Goto orders and the goto preview pass `Some(viewer())`, so planned paths are unchanged. The advisor ZOC memo keeps its two layers (live, and the viewer's); another observer's view is computed without the memo.
- *Bombard targeting.* `bombard_target_in_view` reads the interactive viewer's own sight (`seat_sees_at(owner, ..)`).
- *Presentation.* Event visibility goes through `unit_visible_to_viewer` and `viewer_sees_at`, so it follows the stored viewer.
- Golden save: 176_068 / 0xa2c4_853f_35fc_3860 before, 176_071 / 0x8abf_10c8_2486_23e1 after (`viewer`, plus the seat key of the one-entry map).

#### AD-5

**Entity IDs, row indices and player slots are interchangeable raw integers** — severity med → **med** (confirmed), effort L

Locations: [crates/civcraft-sim/src/sim/state/model/entities.rs:75-81](../crates/civcraft-sim/src/sim/state/model/entities.rs#L75), [crates/civcraft-sim/src/sim/state/model/entities.rs:211-213](../crates/civcraft-sim/src/sim/state/model/entities.rs#L211), [crates/civcraft-sim/src/sim/state/model/terrain.rs:35-37](../crates/civcraft-sim/src/sim/state/model/terrain.rs#L35), [crates/civcraft-sim/src/sim.rs:231](../crates/civcraft-sim/src/sim.rs#L231), [crates/civcraft-sim/src/sim/urban/cities.rs:325](../crates/civcraft-sim/src/sim/urban/cities.rs#L325), [crates/civcraft-sim/src/sim/mobility/movement/transports.rs:251](../crates/civcraft-sim/src/sim/mobility/movement/transports.rs#L251), [crates/civcraft-sim/src/sim/unit/upkeep.rs:357](../crates/civcraft-sim/src/sim/unit/upkeep.rs#L357), [crates/civcraft-sim/src/sim/urban/cities.rs:189](../crates/civcraft-sim/src/sim/urban/cities.rs#L189), [crates/civcraft-sim/src/sim/politics/religion.rs:21](../crates/civcraft-sim/src/sim/politics/religion.rs#L21)

**Evidence.** Unit and city IDs are both `u32` (`Unit.id`, `transport: Option<u32>`, `home_city: Option<u32>`, `Tile.border_city: Option<u32>`). Players are `usize` (`owner`, `nationality`, `Tile.owner`, `foreign_citizens: Vec<(usize, i32)>`), and so are row indices into `units`/`cities`. Signatures mix them: `transfer_traded_city(&mut self, index: usize, buyer: usize)` (city row and player slot), `set_transport(&mut self, index: usize, carrier: Option<u32>)` (unit row and unit ID), `join_city(unit_id: u32, city_id: u32)`, `built_units_for_human: Vec<(u32, u32)>` (city, unit; the order is known only from the push at production.rs:377). Row indices go stale on `cities.remove(index)`. `ReligionId = u32` is a type alias, not a newtype. There are 141 `&self, a: usize, b: usize` signatures.

**Why it matters.** A swapped argument (unit ID for city ID, row index for ID, city index for player) compiles and usually still runs on small fixtures. This is the largest primitive-obsession surface in the core model, and it will make the planned SIM_SPLIT owner extraction riskier because more APIs will cross module boundaries.

**Direction.** Do it incrementally. Add `#[serde(transparent)] struct UnitId(u32)`, `CityId(u32)` and `PlayerId(usize)` (save bytes stay unchanged), start with `Unit.id`/`City.id` and the `*_by_id` lookups, and let the compiler drive callers. Rename `index` parameters to `city_index`/`unit_index` where newtypes are not applied yet. Make `built_units_for_human` a named struct.

**Verifier.** Verified. built_units_for_human is `Vec<(u32, u32)>` (sim.rs:231), with its order known only from the push at production.rs:377. transfer_traded_city(index: usize, buyer: usize) is at cities.rs:325, set_transport(index: usize, carrier: Option<u32>) at transports.rs:251, `pub type ReligionId = u32` at religion.rs:21, and City.id/owner are u32/usize. Minor citation slip: upkeep.rs:357 is change_home_city(unit_index), not a mixed-ID signature. This is a broad primitive-obsession surface with no specific bug shown, so med is appropriate.

**Status (2026-12-10, pass 1): typed at the Command write boundary only.** Partly done on `wave4/structure`; no gameplay change (golden save unchanged at the time, split-baseline reports unchanged). The figures first recorded here, 178_427 / 0xb208_693a_9edb_f348, were stale: the test constant was 178_432 / 0xfb79_6907_4f18_13da, and the wave-5 veterancy change has since moved the hash to 178_432 / 0x2a0a_1d11_7204_dd8f. Not resolved: inside the model, ids are still raw `u32`, so swaps such as `join_city(unit_id, city_id)` below `Simulation::apply` still compile.

- `UnitId` and `CityId` are in [state/entity_ids.rs](../crates/civcraft-sim/src/sim/state/entity_ids.rs). They are `#[serde(transparent)]` with no `From`/`Into`/`PartialEq<u32>`, and tests lock their bincode, JSON (including map keys), ordering and hashing (FastHasher and SipHash) to `u32`, which the model pass relies on.
- Typed entry points: `Unit::unit_id`, `City::city_id`, `Simulation::unit` and `Simulation::city`.
- `built_units_for_human` is now `Vec<BuiltUnit { city, unit }>`, and `take_built_units` returns it.
- Eleven `index: usize` row parameters are renamed `city_index`/`unit_index`, including `transfer_traded_city` (also on the scenario `Drive` trait) and `set_transport`.
- Every unit and city payload in `Command` is typed (`Airlift(UnitId, CityId)`, `Disband { unit_id: UnitId, city_id: Option<CityId> }`, `GoToGroup(Vec<UnitId>, ..)` and so on). `apply` converts to raw only in its dispatch arms. Player slots, the `DeclareFaith` religion id, the `CancelDeal` deal id and `Specialist.index` stay raw.
- Raw boundary baseline: `rg "UnitId::new\(|CityId::new\(" crates src` counts 353 (57 in the desktop crate), mostly call-site wrappers that later passes remove.

**Status (2026-12-10, pass 2): the read facade is typed.** Done on `wave5/followups`, one commit per entity kind plus the `Drive` trait; no gameplay change. The golden save stays 178_432 / 0x2a0a_1d11_7204_dd8f after every step, split-baseline reports match the pre-pass commit, and all 82 registered scenarios produce identical reports and exit statuses. Swapping a unit id and a city id on the client read path, in desktop state or in a scenario `Drive` call no longer compiles.

- `Notification.related_city` is `Option<CityId>`. It is saved, so a mirror-struct test (`notification_encoding_matches_raw_layout`) checks that bincode and JSON bytes equal the old `Option<u32>` layout, and the golden is unchanged.
- Client view ids are typed: `CityManagerView`, `CityListRow`, `CultureCity`, `MinimapCityView`, `RenderedCityView` and `UnitCityActionView` carry `CityId`; `ListedUnit`, `SelectableUnitView`, `UnitFidgetView` and `RenderedUnitView` (with `transport`) carry `UnitId`. The disband, espionage and religion city lists are `Vec<(CityId, String)>`.
- `ClientSimulation` unit and city queries take and return typed ids (`city_manager_view`, `unit_action_view`, `goto_preview_view`, `human_city_at_view`, `selectable_unit_ids_view`, `initial_client_focus_view`, `city_police`, `espionage_quote` and the rest), and the `unit_actions`, `city_manager` and `goto_preview` cache keys are typed. The backing `Simulation` views look up through `Simulation::unit`/`::city` and fill ids from `unit_id()`/`city_id()`.
- Desktop: `Selection` (unit, units, city, viewed city, waiting, skipped), the city panel, ceremonies (`build_order_cities`, `city_states`), espionage choices, input, the stack menu, presentation playback, unit sounds and audio state, and every `UiAction` unit or city payload are typed. The hidden review fixtures return typed ids and `ReviewState` looks up by typed id.
- `Drive` takes `UnitId`/`CityId` (`found_religion(owner, city: CityId, faith: u32)` can no longer swap city and faith). The impl converts to the raw `pub(in crate::sim)` methods; inside `civcraft-sim` the same-named inherent methods still resolve first, which `drive.rs` documents. `transfer_traded_city` keeps its row index.
- Raw boundary count (`(UnitId|CityId)::new(`, outside `#[cfg(test)]` modules): the desktop went from 50 to 8, all reads of still-raw saved state (`CaptureDecision.city_id`, `Outbreak.city_id`, treaty `Concessions` workers and cities). civcraft-sim went from 7 to 29 (the notification callers, the review fixtures, the `Drive` impl and `RenderedUnitView.transport`), and the scenarios crate from 11 to 44, because `WorldBuilder` still returns raw ids. Tests hold 300 (was 281) in civcraft-sim and 30 (was 8) on the desktop. Pass 3 removes most of these at the source.

**Status (2026-12-10, pass 3): the model and save are typed. Resolved for unit and city ids.** Done on `wave6/typed-ids`, one commit for units and one for cities; no gameplay change. The golden save stays 178_432 / 0x2a0a_1d11_7204_dd8f after each step (`#[serde(transparent)]` keeps the bytes), and split-baseline reports match b1d2de03 after each step. Swapping a unit id and a city id now fails to compile everywhere, including below `Simulation::apply` (`join_city(unit_id: UnitId, city_id: CityId)`).

- Model: `Unit.id`, `Unit.transport`, `Unit.home_city`, `City.id` and `Tile.border_city` are typed. `Ids::next_unit_id`/`next_city_id` and `unit_bound`/`city_bound` return typed ids (the counters stay raw inside `Ids`; `next_home_order` stays raw on purpose). `EntityIndexes` is keyed by the typed id, and `unit_by_id`, `unit_index_by_id`, `city_by_id`, `city_index_by_id`, `spawn_unit` and `create_city` take or return typed ids, as do the internal helpers the compiler led to (movement, transport, combat, aviation, upkeep, production, governors, culture, borders, religion, trade routes, espionage).
- Saved state: the save-schema keys (`hunter_targets`, `previous_naval_positions`, `city_founders`, `ai_ground_targets`, `ai_settlement_targets`, `ai_city_bombed_turn`, `ai_guard_targets`, `ai_unit_guards`, `city_governors`, `production_governors`, `city_rapture`, `unit_goto_tiles`, `cargo_order`, `next_unit_id`, `next_city_id`), `GuardTarget`/`GuardState`, the ferry registry, `CaptureDecision`, `Outbreak`, treaty `Concessions` workers and cities (and `TreatyWorker`, `TreatySideView.cities`), `Religion.holy_city` and the religion city map, `WarObjective.muster_city`.
- Outside the model: `trace::Entity::Unit`/`City`, the lifecycle, observation and military observation records, the settlement observations, `national_unit_gold_upkeep().paid`, the `WorldBuilder` unit and city fixtures, every scenario audit, and the headless analyzers.
- What-if units and cities use named constants instead of bare literals: `UnitId::VIRTUAL` (0, the advisors' hypothetical units), `UnitId::VIRTUAL_MAX` and `CityId::VIRTUAL_MAX` (`u32::MAX`).
- Pass 2 slip fixed: `ReviewFixture::terrain_layers` returned the new city's id typed as a `UnitId`; it returns `Option<CityId>` (no caller reads it).
- Raw boundary count (`(UnitId|CityId)::new(`, outside test files and `#[cfg(test)]` modules): civcraft-sim 8 (the allocator, `Ids::new`, and test-only helpers outside test modules), the scenarios crate 2 (event-JSON parsing), headless 2 (trace-filter parsing and a test fixture), the desktop 1. Tests hold about 170. `.get()` remains only where a number is genuinely needed: JSON payload comparisons, `home_order` (drawn from the unit sequence), the list-order arrival tiebreak, `stable_advice_interval`'s hash and save validation of id 0.
- The `unit_row`/`city_row` lookups named below no longer exist. `Simulation::unit`/`::city` and `Unit::unit_id`/`City::city_id` now duplicate `unit_by_id`/`city_by_id` and the `id` fields; collapsing each pair is a mechanical rename left for later.

Deferred:
1. Pass 4: `PlayerSlot(usize)` now that AD-6's seat predicates exist, and real newtypes for `ReligionId` (the `found_religion` faith, `FoundingOption.id`, `declare_faith`) and the deal id (`DealView.id`, `CancelDeal`). Not attempted in pass 3: player slots are `usize` in hundreds of signatures and in `Tile.owner`/`Player` fields that other streams are editing.

#### AD-10

**Global-constant coordinate helpers sit beside per-campaign MapWrap, and native/map coordinates share the same (i32, i32)** — severity med → **low** (partially), effort S

Locations: [crates/civcraft-rules/src/world/topology.rs:44-45](../crates/civcraft-rules/src/world/topology.rs#L44), [crates/civcraft-rules/src/world/topology.rs:141-178](../crates/civcraft-rules/src/world/topology.rs#L141), [crates/civcraft-rules/src/world/topology.rs:182-185](../crates/civcraft-rules/src/world/topology.rs#L182), [crates/civcraft-rules/src/world/topology.rs:249-266](../crates/civcraft-rules/src/world/topology.rs#L249), [crates/civcraft-scenarios/src/scenarios/definitions/war_preparation.rs:76](../crates/civcraft-scenarios/src/scenarios/definitions/war_preparation.rs#L76), [crates/civcraft-sim/src/sim/state/topology.rs:56-57](../crates/civcraft-sim/src/sim/state/topology.rs#L56)

**Evidence.** MapWrap is documented as "Per-campaign geometry. Never global" and `with_dimensions` accepts 16..=512. Yet the free functions `wrap_native` (`native_x.rem_euclid(MAP_W)`), `map_pos_to_native`, `offset_native_by_map` and `wrapped_map_vector` (wraps by MAP_W/MAP_H) use the default-size constants, and scenarios use `offset_native_by_map` to place units. Map-space and native-space positions are both bare `(i32, i32)`. `city_radius` returns an anonymous `(dx, dy, nx, ny)` 4-tuple that callers index as `p.3`.

**Why it matters.** On any non-default map size, the free helpers wrap at the wrong width. Because the native/map distinction lives only in parameter names, a `map_to_native` result can be passed where native coordinates are expected without any compile error.

**Direction.** Move `offset_native_by_map` and `wrapped_map_vector` onto `MapWrap` (they need the width) and deprecate the MAP_W-based versions. Add a named `RadiusTile { offset, pos }` return type for `city_radius*`. Optionally add a `MapPos` newtype for the few map-space call sites; most code stays on native coordinates.

**Verifier.** The free helpers do wrap by the MAP_W/MAP_H constants (topology.rs:141-178), and MapWrap is documented "Never global". city_radius returns the anonymous 4-tuple and tests index it as `p.3`. The risk is latent, though. Outside tests, offset_native_by_map is used only by scenario definitions (war_preparation.rs, ai_paradrops.rs), which build default-size maps with small offsets. wrapped_map_vector, wrap_native and map_pos_to_native have no non-test callers in sim. So the claimed wrong-width behaviour on non-default maps does not affect any live sim path today.

#### AD-11

**ID counters are public fields bumped by hand, and create_city returns the name instead of the ID** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/state/ids.rs:4-9](../crates/civcraft-sim/src/sim/state/ids.rs#L4), [crates/civcraft-sim/src/sim.rs:572-575](../crates/civcraft-sim/src/sim.rs#L572), [crates/civcraft-sim/src/sim/unit/upkeep.rs:363-364](../crates/civcraft-sim/src/sim/unit/upkeep.rs#L363), [crates/civcraft-sim/src/sim/urban/cities.rs:734-735](../crates/civcraft-sim/src/sim/urban/cities.rs#L734), [crates/civcraft-sim/src/sim/urban/cities.rs:784-785](../crates/civcraft-sim/src/sim/urban/cities.rs#L784), [crates/civcraft-sim/src/sim/urban/cities.rs:123-124](../crates/civcraft-sim/src/sim/urban/cities.rs#L123), [crates/civcraft-sim/src/sim/urban/cities.rs:140](../crates/civcraft-sim/src/sim/urban/cities.rs#L140), [crates/civcraft-sim/src/sim/urban/cities.rs:156-159](../crates/civcraft-sim/src/sim/urban/cities.rs#L156)

**Evidence.** `Ids { pub unit: u32, pub city: u32, pub notification: u64 }` is read and incremented inline at about 7 sites. Initial unit creation bypasses `spawn_unit_with_origin` (`Unit::new(game.ids.unit, ...); game.ids.unit += 1`). `home_order` also draws from the unit-ID counter. `create_city` returns `String` (the name), so `found_city` recovers the new city with `self.cities.last_mut().unwrap()` and the trace uses `trace::Entity::City(self.ids.city - 1)`.

**Why it matters.** Recovering identity from 'last pushed' or 'counter minus one' breaks as soon as something else allocates an ID in between. The shared unit/home_order counter is an unnamed coupling.

**Direction.** Add `Ids::next_unit()`, `next_city()` and `next_home_order()` methods, make the fields private, and have `create_city` return `(u32, String)` or the ID.

**Verifier.** The counters are bumped inline at cities.rs:159, 735, 785, upkeep.rs:364, 390, unit_lifecycle.rs:121 and sim.rs:574. create_city returns a String, and found_city uses `cities.last_mut().unwrap()` and `self.ids.city - 1` (cities.rs:123-124, 140). The fields are `pub(in crate::sim)`, not `pub`, so they are already module-scoped. Sharing the home_order counter with the unit counter looks like intentional Freeciv parity, not an accidental coupling. Low severity is right.

#### AD-12

**City entity carries AI advisor memoization fields next to domain state** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/state/model/entities.rs:245-262](../crates/civcraft-sim/src/sim/state/model/entities.rs#L245), [crates/civcraft-sim/src/sim/state/model/entities.rs:403-408](../crates/civcraft-sim/src/sim/state/model/entities.rs#L403)

**Evidence.** `City` holds `ai_building_choice: Option<(Production, f64)>`, `ai_building_next`, `ai_settlement_choice`, `ai_settlement_next`, `ai_domestic_tech_wants: Option<Vec<(Tech, i32)>>`, `ai_domestic_tech_rates: [i32; 3]` and `ai_domestic_tech_next`. That is seven advisor cache fields among about 35, saved for cadence fidelity. Every other advisor cache lives in `ai::AiState`/`AdvisorCaches`, as SIMULATION_STATE.md describes.

**Why it matters.** Every City clone (and hypothetical what-if cities in the advisors) copies these caches, and AI concerns leak into the core model type that client views and saves use. It is the one AI cache that does not follow the documented owner pattern.

**Direction.** Group them into one `CityAdvisorMemo` struct field (`#[serde(flatten)]` keeps the save layout) so the boundary is explicit. Later, move it to `AiState` keyed by city ID, like the other planning caches.

**Verifier.** The seven ai_* fields are on City (entities.rs:245-262), and they are `pub(in crate::sim)`. Their doc comment explicitly justifies this as Freeciv persisting those wants per city, to preserve AI cadence across loads. The comparison to AdvisorCaches in SIMULATION_STATE.md does not hold: those are transient phase caches, while these are persisted. So it is not 'the one cache that breaks the documented owner pattern'. Grouping the fields into one struct is still a reasonable tidy-up.

#### AD-4

**Terrain flags and terrain-change results are &'static str and get re-parsed in several places** — severity med → **low** (partially), effort M

Locations: [crates/civcraft-rules/src/rules/terrain_catalog.rs:34-42](../crates/civcraft-rules/src/rules/terrain_catalog.rs#L34), [crates/civcraft-rules/src/rules/terrain_catalog.rs:46-50](../crates/civcraft-rules/src/rules/terrain_catalog.rs#L46), [crates/civcraft-rules/src/rules/terrain_catalog.rs:57-58](../crates/civcraft-rules/src/rules/terrain_catalog.rs#L57), [crates/civcraft-sim/src/sim/environment/climate.rs:179](../crates/civcraft-sim/src/sim/environment/climate.rs#L179), [crates/civcraft-sim/src/sim/environment/climate.rs:211-219](../crates/civcraft-sim/src/sim/environment/climate.rs#L211), [crates/civcraft-sim/src/sim/environment/climate.rs:236-255](../crates/civcraft-sim/src/sim/environment/climate.rs#L236), [crates/civcraft-mapgen/src/mapgen/rivers.rs:478-490](../crates/civcraft-mapgen/src/mapgen/rivers.rs#L478), [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:108-110](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L108), [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:673-675](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L673), [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:752](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L752)

**Evidence.** In TerrainSpec, `flags: &'static [&'static str]`, `cultivate_result`, `transform_result` and the four `*_result` fields are `Option<&'static str>`. `has_flag(&str)` does a case-insensitive linear scan. climate.rs calls `has_flag("NoCities")` and `has_flag("Frozen")`, and `climate_terrain` re-parses lowercase names with a `panic!("unsupported C2C3 climate terrain result")` fallback. mapgen/rivers.rs:478 hand-writes another Terrain -> rule-name match that duplicates `Terrain::engine_rule_name` (terrain_catalog.rs:659-676). movement_rules copies the results into `Option<String>`. A typed `TerrainFlag` enum already exists, but it is private to sim (movement_rules.rs:752) and callers pass `flag.rule_name()` back in as a string. `is_inaccessible` compares `rule_name == "Inaccessible"`.

**Why it matters.** A catalog typo (for example "Swmp") only surfaces as a runtime panic during global warming, and adding a terrain means updating three name tables. The static catalog is const data, so it could carry typed values at no runtime cost.

**Direction.** Move `TerrainFlag` into civcraft-rules and change `TerrainSpec.flags` to `&'static [TerrainFlag]` and the result fields to `Option<Terrain>` (or a C2C3 rule-name enum). Replace `climate_terrain` and the rivers.rs match with `engine_rule_name` or its inverse. Keep string parsing only in the loader.

**Verifier.** The string-typed TerrainSpec fields and has_flag scan exist (terrain_catalog.rs:34-50). climate_terrain panics on an unknown name (climate.rs:236-255). TerrainFlag is `pub(in crate::sim)` (movement_rules.rs:752), and movement_rules copies the result strings into Option<String>. Two parts are overstated. First, rivers.rs:478-490 is not a duplicate of engine_rule_name: it deliberately maps FloodPlains, GrasslandShield, Coast and others to 0 rather than to their borrowed records. Second, engine_rule_name is many-to-one (Lake|Coast => "Lake"), so climate_terrain cannot simply be replaced by its inverse. The catalog is const data with a fixed set of values, so the panic risk is small.

**Status (2026-12-10, wave 5 follow-ups).** The flag lookups are typed on `wave5/followups`; no gameplay change (split-baseline reports identical). The terrain flags were already typed (`TerrainFlag` in civcraft-rules, climate.rs reads `TerrainFlag::NoCities`/`Frozen`). The last string flag lookups in gameplay code are gone: `ExtraFlag` and `TechFlag` are now `identifier_enum!` types (identifiers.rs) built from the same name tables the loader checks, `ExtraRule::has_flag` takes an `ExtraFlag` (movement_rules.rs and the aviation refuel test pass `ExtraFlag::Refuel`), `player_has_technology_flag` takes a `TechFlag` (`TechFlag::Bridge` for river bridging), and `extra_flag_present` parses the requirement's name to an `ExtraFlag` once, failing as unsupported on an unknown name. Record flag strings stay data. Still open: `is_inaccessible` compares the rule name `"Inaccessible"` (a terrain identity, not a flag), and the `TerrainSpec` result fields are still strings.

**Checked and healthy (Abstractions & data modeling):**

- Rule catalog identities are index newtypes rather than raw ints: Tech(usize) (civcraft-rules/src/rules/research.rs:30), Building(usize) (rules/buildings.rs:11), UnitKind(usize) (sim/state/model/units.rs:7), Government(usize) (sim/politics/government.rs:12).
- Requirement evaluation is typed: RequirementKind comes from a declared vocabulary (rules/engine_rules/identifiers.rs:54), and values are resolved once at load into ResolvedRequirementValue (engine_rules.rs:194-206). Unit class flags use a typed UnitClassFlag set, and unit flags use the typed UnitFlag (sim/unit/unit_catalog.rs:9).
- Query caches follow the documented owner pattern: QueryCaches storage is private, ID-to-row lookups validate the hint against the live row (sim/state/caches/entities.rs:15), and caches are skipped in saves, as docs/SIMULATION_STATE.md describes.
- KnownBy is a compact typed bitset with bounds-asserting set/index and a stable byte serialization (sim/state/model/visibility.rs).
- Game end is written through one function, finish_game (sim/politics/verdict.rs:42-53), so game_over and game_result cannot diverge despite being two fields.
- Unit.army_max_hp is clearly marked derived (#[serde(skip)], rebuilt on load), and max_hit_points() falls back safely when it is 0.
- Production, WorkKind, UnitOrder and UnitState are proper enums with per-variant data rather than flag soups; WorkKind::name and Production::name/cost keep their matches in one place.
- MapWrap encapsulates width and height behind a validated constructor, and tile access goes through map_wrap.index with polar bounds asserts (sim.rs:638-653).

### Rules-data provenance & config

| ID | Severity | Effort | Finding |
|---|---|---|---|
| [R1](#r1) | high → **high** (confirmed) | M | AI city-defense estimate re-implements Defend_Bonus with numbers that contradict effect_table |
| [R2](#r2) | high → **med** (partially) | S | Bombard defense hard-codes terrain defense values that disagree with the conquests.biq TERR records |
| [R4](#r4) | med → **med** (confirmed) | S | Building culture is defined twice and the effect_table History values disagree with buildings.toml on 27 buildings |
| [R5](#r5) | med → **med** (confirmed) | S | Native granary table is loaded but ignored; growth_box and other code hard-code the Town/City/Metropolis thresholds |
| [R7](#r7) | med → **med** (confirmed) | S | Sea-hazard sinking odds come from a forum post, which AGENTS.md excludes as a definite source |
| [R3](#r3) | high → **med** (partially) | M | Conquests corruption/waste and pollution are hand-coded in sim while effect_table keeps dead Freeciv entries for the same mechanics |
| [R6](#r6) | med → **med** (confirmed) | M | Per-government hurry and draft rules are hard-coded in sim instead of in the NativeGovernment table |
| [R9](#r9) | med → **med** (confirmed) | M | effect_table has no per-entry provenance and mixes Civ III overrides into a Freeciv copy |
| [R8](#r8) | med → **low** (partially) | S | Treaty-clause valuations are hard-coded in sim, while the rest of the diplomacy valuation lives in rules/policies.rs |
| [R10](#r10) | low → **low** (partially) | S | Freeciv game.ruleset and combat.h settings live as sim constants instead of in campaign.rs |

#### R1

**AI city-defense estimate re-implements Defend_Bonus with numbers that contradict effect_table** — severity high → **high** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs:446-480](../crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs#L446), [crates/civcraft-sim/src/sim/military/combat_rules.rs:11-14](../crates/civcraft-sim/src/sim/unit/combat_rules.rs#L11), [crates/civcraft-sim/src/sim/military/bases.rs:34-41](../crates/civcraft-sim/src/sim/military/bases.rs#L34), [crates/civcraft-sim/src/sim/urban/settlement.rs:777](../crates/civcraft-sim/src/sim/urban/settlement.rs#L777), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:86-92](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L86), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:256-263](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L256), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:333-336](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L333), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:367](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L367)

**Evidence.** `advisor_city_defend_bonus` adds `CITY_DEFEND_BONUS` (+50) to every land defense, City Walls `+= 100` whatever the size, +50 at `LARGE_CITY_SIZE = 7`, with no Metropolis step and no Civil Defense. It gives Airbase 100 against aircraft and has the comment 'SDI supplies Nuke_Proof, not Defend_Bonus'. The effect table says: Town 0%, City +50, Metropolis +100 (lines 256-259); walls +50 only below size 7 (line 260); civil_defense +50 (line 263); airbase_defense 50 (line 91); and `sdi_defense_1` DefendBonus 100 against Missile (line 336). `Base::defense_bonus` (Fort/Fortress 50, Airbase 50, Airstrip 0) is a third copy, used in settlement scoring.

**Why it matters.** The AI's threat assessment and its counter-unit and wall planning (military_research.rs:66,142; advisor_threats.rs:575,655) work from defense values that real combat does not use. AI defense decisions are therefore miscalibrated: walls are overvalued in big cities, Metropolis and Civil Defense are ignored, and SDI against missiles is missed. Each effect-table edit (as in the Civ III city-size change) silently widens the gap.

**Direction.** Have the advisor estimate DefendBonus through the evaluator with a synthetic attacker context, as real combat does. Failing that, derive a small cached table from `RulesetData` at init and delete the CITY_DEFEND_BONUS, LARGE_CITY_* and FORTIFY_DEFENSE_BONUS constants and `Base::defense_bonus`. Add a parity test comparing advisor and combat defense for a grid of city size, buildings and attacker class.

**Verifier.** Verified at advisor_threats.rs:446-480. It adds CITY_DEFEND_BONUS (50) to every land defense, so a Town gets +50 where the effect table gives 0 (effect_table.rs:256-258). It adds Walls +100 at any size, while city_walls_0 (line 259) gives +50 only below size 7. It gives Airbase 100 against air, where airbase_defense (line 91) gives 50. It has no Metropolis step (line 258), no civil_defense (line 262) and no sdi_defense_1 against Missile (line 336). The results feed military_research.rs:66,142 and advisor_threats.rs:575,655. One detail is off: Base::defense_bonus (bases.rs:34-41) matches the effect-table base values for ground units and is used only as a settlement-scoring heuristic, so it is a consistent copy rather than a contradicting one. The core drift is real.

#### R2

**Bombard defense hard-codes terrain defense values that disagree with the conquests.biq TERR records** — severity high → **med** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/aviation.rs:71-84](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L71), [crates/civcraft-sim/src/sim/mobility/aviation.rs:91-109](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L91), [crates/civcraft-rules/src/rules/civ3_terrain.rs:57-70](../crates/civcraft-rules/src/rules/civ3_terrain.rs#L57)

**Evidence.** `terrain_bombard_defense` matches `Forest | Jungle => 25, Hills => 50, Mountains | Volcano => 100, _ => 10`. CIV3_TERRAIN_RECORDS gives Volcano 80 and Marsh 20. `city_object_bombard_defense` also hard-codes Metropolis 16, City-or-Walls 8, Fortress -4 and Coastal Defense +8, with no source note.

**Why it matters.** AGENTS.md makes the `conquests.biq` TERR records the single terrain authority, and every `Terrain` method reads them. This path silently disagrees for Volcano and Marsh, and the next terrain correction will not reach it.

**Direction.** Replace the match with `tile.terrain.defense_bonus()` (or `civ3_record().defense_bonus`). Move the city and building bombard-defense steps into a named, sourced table next to the aircraft rules, or cite the BIQ or Pedia field they come from.

**Verifier.** aviation.rs:71-84 does hard-code Mountains|Volcano => 100 and lets Marsh fall through to `_ => 10`, while CIV3_TERRAIN_RECORDS (civ3_terrain.rs:67-68) gives Volcano 80 and Marsh 20. So the mismatch and the missing source note on the city steps (lines 91-109) are real. The impact is limited to bombardment of tiles and city objects, and only on two terrains, so 'high' overstates it.

#### R4

**Building culture is defined twice and the effect_table History values disagree with buildings.toml on 27 buildings** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:254](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L254), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:269](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L269), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:294](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L294), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:315](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L315), [data/rulesets/civcraft/content/buildings.toml:464](../data/rulesets/civcraft/content/buildings.toml#L464), [crates/civcraft-sim/src/sim/urban/culture.rs:119](../crates/civcraft-sim/src/sim/urban/culture.rs#L119)

**Evidence.** effect_table contains 33 `History` effects (for example `library_culture` 1, `temple` 1, `pyramids` 2). The sim reads only `building.data().culture_per_turn` from buildings.toml (culture.rs:119); no code reads EffectKind::History. Comparing the two finds 27 mismatches: Library 1 vs 3, Temple 1 vs 2, University 2 vs 4, Great Library 3 vs 5, Manhattan Project 6 vs 2, and so on.

**Why it matters.** The culture exception names the audited `culture_per_turn` in building data as authoritative. The stale History rows look authoritative and invite a wrong edit, and anything that later evaluates History, such as a tooltip or a new advisor, will silently use the wrong numbers.

**Direction.** Delete the `*_culture` History effects, or generate them from buildings.toml. Add a test asserting that no History effect names a building.

**Verifier.** effect_table has 34 History rows (for example library_culture 1 at :294, temple_culture 1 at :347, university_culture 2 at :349, great_library_culture 3 at :366, manhattan_project_culture 6 at :396). The sim reads only building.data().culture_per_turn (culture.rs:119) and EffectKind::NationalHistory. No reader of EffectKind::History exists. buildings.toml gives Library 3, Temple 2, University 4, Great Library 5, Manhattan Project 2 and Cathedral 3, so the mismatches are real.

#### R5

**Native granary table is loaded but ignored; growth_box and other code hard-code the Town/City/Metropolis thresholds** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/urban/cities.rs:1040-1052](../crates/civcraft-sim/src/sim/urban/cities.rs#L1040), [crates/civcraft-rules/src/rules/native/economy.rs:56-66](../crates/civcraft-rules/src/rules/native/economy.rs#L56), [crates/civcraft-sim/src/sim/finance/economy/ruleset.rs:43-44](../crates/civcraft-sim/src/sim/finance/economy/ruleset.rs#L43), [crates/civcraft-sim/src/sim/finance/economy/ruleset.rs:777-794](../crates/civcraft-sim/src/sim/finance/economy/ruleset.rs#L777), [crates/civcraft-sim/src/sim/military/combat_rules.rs:13](../crates/civcraft-sim/src/sim/unit/combat_rules.rs#L13), [crates/civcraft-sim/src/sim/mobility/aviation.rs:98-100](../crates/civcraft-sim/src/sim/mobility/aviation.rs#L98), [crates/civcraft-sim/src/sim/urban/cities/production.rs:176](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L176), [crates/civcraft-sim/src/sim/urban/cities/production.rs:204](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L204)

**Evidence.** `NativeCityEconomy.granary_food_initial = [20 x6, 40 x6, 60]` and `granary_food_increment` are copied into `CityEconomySettings` (ruleset.rs:70-71) and never read. `growth_box` re-hard-codes `if size <= 6 {20} else if size <= 12 {40} else {60}`. The thresholds 6/12 (or 7/13) also appear as literals in the size limit (6/12/16), LARGE_CITY_SIZE = 7, the bombard defense, `celebrate_size_limit: 6` and effect_table MinSize "7"/"13". In production.rs the default-production list wants an Aqueduct only at `city.size >= 7`, which cannot happen: without fresh water a city is capped at 6 until it has an Aqueduct, and with fresh water it never needs one.

**Why it matters.** There is one Civ III concept (the BIQ GAME city-size levels and food box) with no single home. Tuning the table does nothing, and a threshold change needs about 8 coordinated edits. The Aqueduct literal shows the drift is already producing dead logic.

**Direction.** Make `growth_box` index `granary_food_initial`, which is Freeciv's own semantics. Add `town_max_size`/`city_max_size` (with a BIQ source note) to NativeCityEconomy and read them from the size limit, combat, bombard and production code. Fix the Aqueduct trigger to compare against the size limit.

**Verifier.** growth_box (cities.rs:1040-1052) hard-codes 20/40/60 by size <=6/<=12. granary_food_initial and granary_food_increment are only copied into CityEconomySettings (ruleset.rs:43-44,70-71) and asserted non-empty, never indexed. The thresholds also appear as literals in city_size_limit_from_ruleset (6/12/16), LARGE_CITY_SIZE=7 and aviation's 13/7. production.rs:176 and :204 want an Aqueduct at size >= 7. That is effectively unreachable: without fresh water a city is capped at 6 until it has an Aqueduct, and with fresh water it has no use for one. The only exception is edge cases such as losing an Aqueduct.

#### R7

**Sea-hazard sinking odds come from a forum post, which AGENTS.md excludes as a definite source** — severity med → **med** (confirmed), effort S

Locations: [crates/civcraft-sim/src/sim/environment/sea_hazard.rs:12-22](../crates/civcraft-sim/src/sim/environment/sea_hazard.rs#L12), [AGENTS.md:25-29](../AGENTS.md#L25)

**Evidence.** The module doc says 'The chance is measured, not documented: 50% per turn ended in unsafe water, 25% for a Seafaring civilization ... (CivFanatics, "Sinking chances of Seafaring and non-Seafaring civilizations", Conquests 1.22)'. AGENTS.md lists no recorded exception for sea hazard and says forum posts are not definite sources; it says to 'ask the owner rather than choosing'.

**Why it matters.** This is the only one of the sim's environmental-risk mechanics that rests on community evidence without a recorded owner decision. Volcanoes, war weariness and Great Leaders each have an AGENTS.md entry that records the provisional numbers. Without one, a later parity pass cannot tell whether 50/25 is authorized.

**Direction.** Ask the owner. If kept, add a short 'Recorded exception: sea hazard' entry to AGENTS.md, as for volcanoes, and move the two percentages next to the unit flags in civcraft-rules.

**Verifier.** sea_hazard.rs:11-14 cites a CivFanatics forum measurement for the 50%/25% values (SINK_PERCENT and SEAFARING_SINK_PERCENT, lines 19-22). The AGENTS.md exception headings (lines 37-519) contain no sea-hazard entry. AGENTS.md:25-29 says forum posts are not definite sources and that the owner should be asked.

#### R3

**Conquests corruption/waste and pollution are hand-coded in sim while effect_table keeps dead Freeciv entries for the same mechanics** — severity high → **med** (partially), effort M

Locations: [crates/civcraft-sim/src/sim/finance/economy/ruleset.rs:553-676](../crates/civcraft-sim/src/sim/finance/economy/ruleset.rs#L553), [crates/civcraft-sim/src/sim/environment/pollution.rs:70-97](../crates/civcraft-sim/src/sim/environment/pollution.rs#L70), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:106-128](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L106), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:71-72](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L71), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:434](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L434), [crates/civcraft-rules/src/rules/engine_rules/loader.rs:199-204](../crates/civcraft-rules/src/rules/engine_rules/loader.rs#L199)

**Evidence.** `conquests_waste_fraction` embeds the government distance factors (Democracy 0.5, Feudalism 1.25, Despotism 1.5, Communism 0.0), a fixed 90% optimal-city percentage for AI players, FP/SPHQ +0.375, Courthouse/Police 0.5/0.75 multipliers, a 0.90 cap and the map-size OCN ladder 14/17/20/28/36, all without a source note. `pollution_risk` hard-codes the reductions for Recycling, Hydro, Hoover, Solar and Nuclear, Factory/Mfg/Offshore +25 and Mass Transit -50. Meanwhile no sim code reads the 34 OutputWaste/OutputWasteByDistance/OutputWastePct entries or the 17 PolluProdPct/PolluPopPct entries (grep finds no reader). Several of those name governments the campaign does not have (Tribal, Federation, Fundamentalism), which the loader explicitly whitelists (loader.rs:201).

**Why it matters.** Both cases break the AGENTS.md rule that values live in rules tables with a traceable source. A maintainer editing `corruption_democracy` or `recycling_center` in effect_table changes nothing, while the effective numbers sit unannotated in sim. The whitelist of phantom governments keeps Freeciv-only rows alive indefinitely.

**Direction.** Move the Conquests waste and pollution parameters into a typed struct in civcraft-rules (native/economy.rs or a new native/waste.rs) with a BIQ/Pedia source note on each field, or mark them provisional per AGENTS.md. Delete the dead OutputWaste*/Pollu* rows. Then drop Tribal, Federation and Fundamentalism from the loader whitelist along with the rows that need them.

**Verifier.** Confirmed: conquests_waste_fraction (ruleset.rs:568-676) embeds the government factors, AI 90%, 0.375, Courthouse/Police multipliers, the 0.90 cap and the OCN ladder (553-566) with no source notes. pollution_risk (pollution.rs:70-97) is hand-coded. No sim code reads OutputWaste*/Pollu* (grep finds them only in identifiers.rs). effect_table has 35 OutputWaste and 18 Pollu rows, and loader.rs:199-204 whitelists Tribal/Fundamentalism/Federation. Two corrections: pollution_risk mirrors the Freeciv civ2civ3 Pollu effects rather than a Conquests rule. And this is a dead-configuration maintenance trap rather than a live behavior bug, so the severity is med, not high.

#### R6

**Per-government hurry and draft rules are hard-coded in sim instead of in the NativeGovernment table** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-sim/src/sim/urban/buildings.rs:9-10](../crates/civcraft-sim/src/sim/urban/buildings.rs#L9), [crates/civcraft-sim/src/sim/urban/buildings.rs:86-116](../crates/civcraft-sim/src/sim/urban/buildings.rs#L86), [crates/civcraft-sim/src/sim/military/draft.rs:7-28](../crates/civcraft-sim/src/sim/military/draft.rs#L7), [crates/civcraft-rules/src/rules/native/governments.rs:17-33](../crates/civcraft-rules/src/rules/native/governments.rs#L17)

**Evidence.** `rush_cost` allows gold rushing only under Monarchy, Republic, Democracy and Fascism, at `4 * missing`, doubled at 0 shields. `pop_rush_cost` allows it under Despotism, Feudalism and Communism with `POP_RUSH_SHIELDS_PER_CITIZEN = 20` and `POP_RUSH_UNHAPPY_TURNS = 20`. `draft_limit` matches Republic/Democracy 1, Communism 3, others 2, with `MIN_SIZE = 7`. None of these has a source note. NativeGovernment already holds Conquests GOVT fields with sources (`war_weariness`, `worker_speed_percent`).

**Why it matters.** The Conquests GOVT record has hurry-method and draft-limit fields, so these are definite-source values under AGENTS.md priority 2. They lack the required file/record/field note and are split away from the table that holds the government's other GOVT data. Adding or adjusting a government means editing scattered `matches!` arms.

**Direction.** Add `hurry_method` (enum Gold/Population/None), `draft_limit` and the per-citizen/unhappy-turn constants to NativeGovernment/GovernmentSpec, citing the BIQ GOVT field. Then have `rush_cost`, `pop_rush_cost` and `can_draft` read them. Mark any value without a BIQ source as provisional.

**Verifier.** buildings.rs:9-10 and 86-116 hard-code the gold-rush governments and 4x cost (doubled at 0 shields), plus the pop-rush governments, 20 shields per citizen and 20 unhappy turns. draft.rs:7-28 hard-codes MIN_SIZE 7, RESENTMENT_TURNS 20 and draft_limit 1/3/2. None has a BIQ source note. NativeGovernment (governments.rs:17-33) already holds sourced GOVT fields such as war_weariness and worker_speed_percent. The AGENTS.md Civ III precedence exception does not excuse a missing source note.

#### R9

**effect_table has no per-entry provenance and mixes Civ III overrides into a Freeciv copy** — severity med → **med** (confirmed), effort M

Locations: [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:1-6](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L1), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:256-257](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L256), [crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:284-286](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs#L284), [crates/civcraft-rules/src/rules/engine_rules/campaign.rs:1-6](../crates/civcraft-rules/src/rules/engine_rules/campaign.rs#L1)

**Evidence.** The module header says only that effects sum 'in the order Freeciv evaluates them'. Of 469 `effect(...)` rows, only two blocks carry a source comment (the city-size defense and Harbor notes). There are Civ III changes, such as the city-size defense, Civil Defense +50 and the Commercial Dock, but nothing marks which rows are verbatim civ2civ3 `effects.ruleset` and which are Conquests or owner edits. campaign.rs, by contrast, names the game.ruleset section for each constant.

**Why it matters.** AGENTS.md requires noting the source so a value 'can be re-checked'. Without row tags, a Freeciv re-sync or a Civ III audit cannot tell which rows are safe to overwrite. That ambiguity is how the stale History and waste rows (R3, R4) survived.

**Direction.** Add a header naming the pinned `reference/freeciv/data/civ2civ3/effects.ruleset` revision as the default source. Tag each deviating row (or group) with a `// Civ III: <BIQ record/Pedia key>` or `// owner: <date>` comment, and optionally add a test that untagged rows match the pinned ruleset by name and value.

**Verifier.** The effect_table.rs header (lines 1-6) mentions only Freeciv evaluation order. Of 468 effect rows, only two comment blocks carry provenance (256-257 for city-size defense, 284-286 for Harbor). Other Civ III deviations, such as city_walls_0 gated by MinSize 7 and Civil Defense, are untagged. campaign.rs:1-6 and its per-constant comments (for example :20-26) do name the ruleset section for each value. The claim that this missing tagging caused R3 and R4 is speculative, but the provenance gap itself is real.

#### R8

**Treaty-clause valuations are hard-coded in sim, while the rest of the diplomacy valuation lives in rules/policies.rs** — severity med → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs:12-38](../crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs#L12), [crates/civcraft-sim/src/sim/politics/diplomacy/offers.rs:11](../crates/civcraft-sim/src/sim/politics/diplomacy/offers.rs#L11), [crates/civcraft-sim/src/sim/politics/diplomacy/deals.rs:6](../crates/civcraft-sim/src/sim/politics/diplomacy/deals.rs#L6), [crates/civcraft-rules/src/rules/policies.rs:52-71](../crates/civcraft-rules/src/rules/policies.rs#L52), [docs/RULESET_CONFIGURATION.md:127](../docs/RULESET_CONFIGURATION.md#L127)

**Evidence.** clauses.rs defines EMBARGO_BASE_COST 80, PASSAGE_COST 60, WAR_COST 600, ALLIANCE_TRUST_LOVE 100, CONTACT_VALUE 40, PROTECTION_BREAK_EVEN_LOVE 150, WORKER_GOLD_PER_SHIELD 2 and CLAUSE_ASK_TURNS 30. offers.rs has DEMAND_RESENTMENT 3000. `NegotiationPolicy` in policies.rs holds the equivalent map, aid and peace valuations (`map_tiles_per_gold`, `peace_force_value` ...). RULESET_CONFIGURATION.md says 'Diplomacy policy parameters live directly in src/rules/policies.rs'.

**Why it matters.** Clause values are covered by a recorded exception, but tuning diplomacy now means editing two crates, and the documented home is wrong for half the knobs. DEAL_TURNS = 20 is the Civ III deal length and should carry a source note.

**Direction.** Move the clause constants into a `ClausePolicy` struct beside `NegotiationPolicy` in policies.rs, and read them via `policy()`. Add a source note to DEAL_TURNS.

**Verifier.** The constants exist as described (clauses.rs:12-38, offers.rs:11, deals.rs:6). However, the AGENTS.md recorded exception 'Civ III treaty clauses' (around lines 245-247) explicitly says the clauses 'live in clauses.rs (valuation, validation, execution)'. Their placement is therefore the documented home, not drift. What remains: RULESET_CONFIGURATION.md:127 points to the stale path src/rules/policies.rs, and DEAL_TURNS has no source note.

#### R10

**Freeciv game.ruleset and combat.h settings live as sim constants instead of in campaign.rs** — severity low → **low** (partially), effort S

Locations: [crates/civcraft-sim/src/sim/mobility/movement_rules.rs:14-18](../crates/civcraft-sim/src/sim/unit/movement_rules.rs#L14), [crates/civcraft-sim/src/sim.rs:188-191](../crates/civcraft-sim/src/sim.rs#L188), [crates/civcraft-sim/src/sim/military/combat_rules.rs:9-14](../crates/civcraft-sim/src/sim/unit/combat_rules.rs#L9), [crates/civcraft-rules/src/rules/engine_rules/campaign.rs:20-26](../crates/civcraft-rules/src/rules/engine_rules/campaign.rs#L20)

**Evidence.** `MOVE_FRAGMENTS = 6` and `IGTER_COST = 2` (game.ruleset `move_fragments`/`igter_cost`) are defined in movement_rules.rs, and MOVE_FRAGMENTS is duplicated under cfg(test) in sim.rs:190. POWER_FACTOR and the defend bonuses sit in combat_rules.rs. campaign.rs is documented as the home for each game.ruleset setting with its section name (for example `INITIAL_CITY_RADIUS_SQ`).

**Why it matters.** These are small duplicates, but they split the 'engine settings' table across crates and leave two copies of move_fragments to keep in sync.

**Direction.** Move `MOVE_FRAGMENTS`/`IGTER_COST` into campaign.rs with their game.ruleset citation, and have sim.rs's test constant re-export it.

**Verifier.** MOVE_FRAGMENTS and IGTER_COST are in movement_rules.rs:13-17, cited only by setting name, not in campaign.rs. The sim.rs:188-190 test constant is deliberately labeled 'Historical movement fixtures use the original six-fragment scale', so it is a fixture scale rather than an accidental duplicate. POWER_FACTOR comes from combat.h, a Freeciv engine constant rather than a game.ruleset setting, so it does not belong in campaign.rs. Only the move_fragments/igter_cost relocation stands, and it is a minor tidy-up.

**Checked and healthy (Rules-data provenance & config):**

- crates/civcraft-rules/src/rules/engine_rules/campaign.rs: each engine setting cites its pinned civ2civ3 game.ruleset section or server setting (for example DISASTER_FREQUENCY, INITIAL_CITY_RADIUS_SQ, MIGRATION_PML).
- crates/civcraft-rules/src/rules/civ3_terrain.rs: the 14 TERR records are checked field-by-field against tests/fixtures/civ3_terrain_records.json, and a compile-time assert catches missing names. This is the model to follow.
- NativeGovernment war_weariness and worker_speed_percent (native/governments.rs:27-32) carry BIQ GOVT notes and are read through Government accessors (politics/government.rs:105-123). Rate cap, empire size and civil-war chance come from effect_table via government_base_effect.
- Native TOML catalogs (units, buildings, technologies, civilizations, experience, religion) are embedded by a single include_str! path each from crates/civcraft-rules/src/rules/native/*. There is no divergent second loading path, and src/client only embeds presentation data (data/presentation/unit_animation_pacing.toml).
- civcraft-profile-schema is a headless turn-profile report schema, not ruleset configuration. Only sim (io/trace.rs) and tools share it, so it is not a divergent config path.
- Owner-exception modules document their provisional numbers in place and in AGENTS.md: war_weariness.rs, volcanoes.rs, the aircraft SAM/AA constants (aviation.rs:591), culture thresholds, and Great Leader odds in native/settlements.rs, which carries a 'community-documented' note.
- Real combat reads DefendBonus/FortifyDefenseBonus through the effect evaluator (the only divergence is the AI estimate in R1), and CombatRulesetSettings are typed in engine_rules/combat.rs.
- AI economy constants port Freeciv and cite their source (ai_economy.rs:8 cites daihand.c dai_manage_taxes). AI strategy reserves are in policies.rs StrategyCatalog.
- civcraft-mapgen constants are Freeciv mapgen ports (MAX_COLATITUDE, ocean depth) with source comments, and no gameplay rule values leak there (MAX_COLATITUDE is defined twice, temperature.rs:10 and terrain.rs:234, which is trivial).
- The building-name alias table in engine_rules/loader.rs:77 makes Freeciv spellings ("Shakespeare's Theatre") resolve, and unknown names fail at load.

## Doc drift

- (Boundaries & layering) docs/SIMULATION_STATE.md:219-222 says the client 'does not ... call rule methods, and only test code names `Simulation` directly'. In fact src/desktop.rs:164-322, src/client/saves.rs:102/250 and src/client/autosave.rs:27 name and call `Simulation` in production.
- (Boundaries & layering) docs/SIMULATION_STATE.md:203-217 'Module layering' omits the profile_schema and tools layers and the `sim -> profile_schema` edge that src/layering_tests.rs:59-61 allows.
- (Boundaries & layering) docs/ARCHITECTURE_EVALUATION.md C2 (lines ~145-150) still cites '6 `pub` fields on `Simulation`' (all fields are now private) and a `test-support` feature with civcraft-mapgen in sim [dependencies]. SIM_SPLIT_PLAN says test-support was removed in ac39c134, and `civcraft-rules::test_support` (lib.rs:8-9) and `civcraft_mapgen::seeded_map` (lib.rs:12-15) are now unconditionally `#[doc(hidden)] pub`.
- (Boundaries & layering) The docs/ARCHITECTURE_EVALUATION.md crate diagram (lines ~12-21) shows civcraft-sim as '[dev/test-support -> mapgen]' and omits the sim→profile-schema edge. The root crate's headless binaries actually reach the sim through civcraft-headless, not directly.
- (Boundaries & layering) docs/ARCHITECTURE_EVALUATION.md C1 Batch 6 claims the last display text left the sim views. Religion, vassal and espionage text and views remain in rule modules (B3).
- (Boundaries & layering) docs/ARCHITECTURE_EVALUATION.md C5 is marked 'Done' for layering_tests blind spots, but the facade, intra-sim and lib.rs/alias gaps in B4 remain. C1's size figures (client_api 758 LOC, review_fixture at :543) are stale: it is now 977 LOC, with review_fixture at :635.
- (Boundaries & layering) docs/SIM_SPLIT_PLAN.md Step 5 says 'nothing was widened beyond `pub(in crate::sim)`', but several agents/ advisor methods are plain `pub` (B2). Its measurement header (sim.rs 809 lines) is also stale: sim.rs is now 764 lines.
- (Boundaries & layering) crates/civcraft-sim/src/sim/drive.rs:5-7 says only state-mutating internals go through Drive, yet `cached_settlement_choice(&mut self)` is a plain pub method.
- (DRYness & duplication) docs/ARCHITECTURE_EVALUATION.md B5, Batch 1 status: says `fc7f1396` added `unit_rating` 'replacing 15 formula copies', but advisor_threats.rs:821-824 still inlines the formula with its own `ADVISOR_POWER_DIVIDER` (advisors.rs:25).
- (DRYness & duplication) docs/ARCHITECTURE_EVALUATION.md B3 status: says 'The remaining name lookups are a test and the data-driven combat-bonus flag', but combat.rs:558-565 still calls `record.has_flag("Refuel")` and does a case-insensitive string scan of `native_to`.
- (DRYness & duplication) docs/ARCHITECTURE_EVALUATION.md B3 lists only the guards/explorer parallel nativity tables as fixed. It does not mention the remaining hand-coded nativity and class approximations in transports.rs:24-26 (`naval_city_access`) and pf_actions.rs:290-301 (`pf_extra_class_defense`), or the hardcoded `Galley | Submarine` shore-attack checks in pf_actions.rs and offense.rs.
- (DRYness & duplication) docs/ARCHITECTURE_EVALUATION.md line 66 file sizes are stale: aviation.rs is 2000 lines (doc 1,994), movement.rs 1866 (doc 1,805), movement/combat.rs 1533 (doc 1,625), movement/tests.rs 2294 (doc 2,001), movement_rules.rs 1802 (doc 1,808).
- (Organization & module structure) docs/FREECIV_AI_ALGORITHM_AUDIT.md has 29 markdown links that use pre-workspace paths, for example `(../src/sim/agents/ai/hunter.rs)` on line 52. They should point to ../crates/civcraft-sim/src/sim/..., so every link is broken. docs/README.md lists this file as a source of truth.
- (Organization & module structure) docs/FREECIV_GAMEPLAY_PORT_PLAN.md (16 references, for example line 24 `src/rules/technologies.rs` and lines 174-175 'Keep rule definitions ... under `src/rules/` ... owning `src/sim/` subsystem') and FREECIV_GAMEPLAY_PORT_MAINTENANCE.md (`src/mapgen/placement.rs`, `src/rules/engine_rules/extras.rs`, ...) still use the paths from before the crate split. DEALS.md, RELIGION.md, RULESET_CONFIGURATION.md and CIV3_UNIT_ROSTER.md each have one or two such references.
- (Organization & module structure) docs/ARCHITECTURE_EVALUATION.md A3 is marked 'Done ... one module layout', but the sim crate has 21 #[path] attributes (ORG-5). It still links to the deleted sim/research_phase.rs, sim/roster_actions.rs and src/client/tileset/mod.rs. The A2 line counts are stale: movement/tests.rs is listed as 2,001 lines and is now 2,294; movement.rs is listed as 1,805 and is now 1,866; movement/combat.rs is listed as 1,625 and is now 1,533.
- (Organization & module structure) docs/README.md says 'obsolete historical and migration-only notes have been removed' but does not index ARCHITECTURE_EVALUATION.md, SIM_SPLIT_PLAN.md or CLIENT_GAME_PLAN.md. SIM_SPLIT_PLAN and CLIENT_GAME_PLAN are finished plans (their outcomes are recorded) and are now history, not plans. Archive them or label them as decision records.
- (Organization & module structure) docs/superpowers/plans/2026-12-08-era-splash.md is an implementation plan for a feature that is now shipped (src/client/era_splash.rs). The specs in docs/superpowers/specs/ say 'Status: implemented'. The directory is outside the docs index, and only AGENTS.md links to two of the specs.
- (Organization & module structure) SIM_SPLIT_PLAN.md 'Step 2 layout' says the movement/combat child stayed as a pair with no renames. That is accurate, but no doc records that combat now lives under mobility/ (ORG-3).
- (Abstractions & data modeling) crates/civcraft-sim/src/sim.rs:12-14 says per-player observations are 'kept distinct from live map state', but Tile still carries human-only seen/visible/stealth_visible/last_seen_owner (sim/state/model/terrain.rs:35-41).
- (Abstractions & data modeling) docs/ARCHITECTURE_EVALUATION.md B3 (Batch 1 status) says 'The remaining name lookups are a test and the data-driven combat-bonus flag', but string flag lookups remain in gameplay code: climate.rs:179/211-219 ("NoCities", "Frozen"), movement/combat.rs:558 ("Refuel"), action_rules/requirements.rs:669 ("Bridge"), plus all action names as &str.
- (Abstractions & data modeling) crates/civcraft-sim/src/sim/environment/climate.rs:383-386 test comment says 'an ISO tile has only six directions', but the function under test uses EIGHT_WAY_DIRS (8 slots, climate.rs:186-187).
- (Abstractions & data modeling) crates/civcraft-rules/src/world/topology.rs:181 says MapWrap is 'Never global', yet the same module's free helpers (wrap_native, offset_native_by_map, wrapped_map_vector at :153-178) wrap by the global MAP_W/MAP_H.
- (Abstractions & data modeling) docs/ARCHITECTURE_EVALUATION.md has no data-modeling or ID-typing section at all. Primitive obsession (raw u32/usize IDs, positional rate and specialist arrays) is not tracked in Round 2, and docs/SIM_SPLIT_PLAN.md lists `ids` only as a narrow field without noting the hand-incremented counters.
- (Rules-data provenance & config) docs/RULESET_CONFIGURATION.md:15,55,70,118,121,124,127,146,154 still cite `src/rules/...` and `src/sim/politics/government.rs`. Those paths moved to crates/civcraft-rules/src/rules/... and crates/civcraft-sim/src/sim/...; src/rules no longer exists.
- (Rules-data provenance & config) data/rulesets/civcraft/README.md:6 and its later paragraphs (bindings.rs, native/, policies.rs, effect_table.rs, action_enablers.rs, terrain_catalog.rs, extras.rs) use the same stale `src/rules/` prefix.
- (Rules-data provenance & config) docs/RULESET_CONFIGURATION.md:127 says diplomacy policy parameters live in policies.rs, but the treaty-clause valuations are in crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs:12-38 (R8).
- (Rules-data provenance & config) docs/RULESET_CONFIGURATION.md:122-126 presents effect_table as supplying government economics, but does not say that corruption, waste and pollution are hand-coded in sim (economy/ruleset.rs, environment/pollution.rs), or that the effect_table rows for them are unused (R3).
- (Rules-data provenance & config) docs/RULESET_CONFIGURATION.md: the Units section says 'The complete accepted vocabulary is in src/rules/unit_capabilities.rs'; the path is now crates/civcraft-rules/src/rules/unit_capabilities.rs.

**Status (2026-12-11, wave 14).** Each bullet above was re-checked against `18d2bd34`.

- Fixed in wave 14: SIMULATION_STATE.md "Module layering" now names `profile_schema`, `tools`, `paths`, `world_setup` and the `sim -> profile_schema` edge and points at `ALLOWED`; ARCHITECTURE_EVALUATION.md gains dated status lines for B3 (mostly done: only `naval_city_access` keeps a hand-coded Galley nativity), B5 (done, DRY-8), C5 (done, B4 `df232419` plus `sim/layering_tests.rs`) and a dated-size note under C1 (`client_api.rs` 1,204 lines, `review_fixture` at :796); SIM_SPLIT_PLAN.md says `cached_settlement_choice` now goes through `Drive`; RULESET_CONFIGURATION.md says the corruption class, hurry method and draft limit come from the BIQ GOVT records in `native/governments.rs` and the provisional waste parameters from `native/waste.rs`; the last four FREECIV_AI_ALGORITHM_AUDIT.md links to moved AI files; three moved paths in FREECIV_GAMEPLAY_PORT_PLAN.md; the era-splash plan and spec are marked shipped/implemented; stale file paths in `AGENTS.md` (trait tests) and the great-leader spec (`state/unit_rules.rs`); the `MapWrap` comment in `topology.rs` and the observation sentence in `sim.rs` match the code. The 44 links in this review that pointed at files moved since 2026-12-10 now point at the new files; their line anchors are still the 2026-12-10 lines.
- Already fixed before wave 14: the SIMULATION_STATE.md facade sentence; the ARCHITECTURE_EVALUATION.md crate diagram, C1 Batch 6 claim, C2 `pub` fields and `test-support`, A2/A3 sizes and dead links (dated re-measurements and "now" notes), and the missing data-modeling section; SIM_SPLIT_PLAN.md's Step 5 "nothing widened" claim, its `sim.rs` size (dated) and the record of combat moving to `military/`; the `drive.rs` doc (`cached_settlement_choice` is on `Drive`); the `climate.rs` test comment (now eight directions); the `src/rules`/`src/sim` paths in FREECIV_GAMEPLAY_PORT_*, DEALS, RELIGION, RULESET_CONFIGURATION, CIV3_UNIT_ROSTER and `data/rulesets/civcraft/README.md`; the RULESET_CONFIGURATION `clauses.rs`/`policies.rs` split and effect_table note; the docs/README.md index (all docs, completed plans as decision records); the hand-incremented id counters (now the typed `Ids` allocator, AD-5).
- Left as is: dated measurement sections and 2026-12-09 location lists that name old paths with a "now ..." note (ARCHITECTURE_EVALUATION.md A2/A3/C5, SIM_SPLIT_PLAN.md's measurement tables), and the old paths quoted in the bullets above, since they record what was found. `docs/SCENARIOS.md`'s `tests/helpers.rs` is a per-module pattern, and `data/civ2civ3/`/`data/default/` in the Freeciv docs are paths inside `reference/freeciv`.

## Method

Generated by a 10-agent workflow on 2026-12-10: five read-only lens reviewers, each followed by an adversarial verifier that re-opened every cited location. Refuted: 0 of 51; downgraded: 13. Line numbers reflect the working tree on that date.


## Wave 0: source research for owner decisions (2026-12-10)

`conquests.biq` was decompressed and parsed. The parse matches all 721 fields in `civ3_building_records.json` and `civ3_terrain_records.json` exactly, and all 8 GOVT records match the Conquests Civilopedia's stat lines. "Pedia" below means `source/Conquests/Text/Civilopedia.txt`. *Definite* has the meaning AGENTS.md gives it.

### Settled by definite sources

| Item | Definite value | Code today |
|---|---|---|
| Fascism hurry method (R6) | GOVT `hurrying`=1, Forced Labor (pop rush); Pedia 1536 | `rush_cost` allows **gold** rush under Fascism. **Bug.** |
| Communism draft limit (R6) | GOVT `draftLimit`=2; Pedia 655 | `draft_limit` returns **3**. **Bug.** |
| Gold per shield, shields per citizen, whip and draft penalty turns | RULE 4 / 20 / 20 / 20 | match |
| Draft minimum size 7 | Pedia 657-658 | match |
| Optimal cities by world size | WSIZ 14/17/20/28/36 | match |
| Optimal-city % by difficulty | DIFF 100/95/90/85/80/70/60/50 | match for the human. **AI is fixed at 90** (`ruleset.rs:584`), but it should use the game difficulty |
| Town/City/Metropolis defence | RULE 0/50/100, sizes ≤6/≤12/≥13 | effect_table matches. The AI estimate does not (R1) |
| Walls | BLDG +50, land only, **towns only**, bombard defence 8; Pedia 4375 | effect_table matches. The AI estimate gives +100 at any size. The bombard code applies "City or Walls" and also counts it against ships |
| Coastal Fortress | BLDG `navalDefenceBonus` 50, `navalBombardDefence` 8 | effect_table has **+100** (`effect_table.rs:265-266`). **Mismatch** |
| Civil Defense | BLDG +50 at any size | effect_table matches. The AI estimate leaves it out |
| Great Wall | acts as Walls in every city on its continent, ×2 against barbarians; Pedia 5134 | effect_table has the Freeciv +50 (line 367). **Mismatch** |
| Terrain defence | TERR: Volcano 80, Marsh 20, river 25 | the bombard code uses Volcano 100 and Marsh 10, and has no river bonus (R2) |
| Tribal, Federation, Fundamentalism | not in Conquests GOVT (8 records) | the effect_table rows for them can never fire, so delete them |
| Safe-ocean neighbours (DRY-2) | Civ III bases safety on the unit's own tile terrain (SinksInSea/Ocean), with no adjacency rule. **Freeciv** `is_safe_ocean` (`common/map.c:712`) uses `adjc_iterate`, meaning all adjacent tiles, which is 8 on CivCraft's grid | The 6-way filter in `movement.rs::safe_ocean_at` came from civ2civ3's ISO|HEX server default and is a porting mistake. **Use 8.** `coast_strict` is set on no unit today, so it has little effect in play |

### Not settled by any definite source (owner decision needed)

- **Sinking odds 50% / 25% (R7):** the BIQ has the sink flags, the Great Lighthouse `safeSeaTravel` flag and the Seafaring trait ("less likely to sink", Pedia 642), but no percentages. The unknown RULE fields are unidentified, including by C3X. The best evidence is the CivFanatics Conquests 1.22 measurement, which tested Ocean only. The Freeciv fallback (early ships simply cannot enter deep ocean) would contradict the definite Civ III flags. *Recommendation:* record this as an owner exception.
- **Corruption and waste formula (R3):** the per-government corruption *class* is definite. Anarchy Catastrophic, Despotism Rampant, Monarchy and Feudalism Problematic, Communism Communal, Republic and Fascism Nuisance, Democracy Minimal. The numbers built on top of it are not: the distance factors (and Feudalism ≠ Monarchy even though both are in the same class), FP/SPHQ +0.375, Courthouse/Police 0.5/0.75, the 0.90 cap, the rank formula and the WLTKD factor all come from community formula threads.
- **Doubled gold-rush cost at 0 shields (R6):** a community rule, not in the BIQ or the Pedia.
- **Pollution magnitudes:** the BIQ has per-building `pollution` (Factory, Mfg Plant, Coal Plant and Offshore 2, Iron Works 4) and the Mass Transit/Recycling flags, but no formula. The code uses civ2civ3 values.
- **Bombard-defence composition (R2):** base 16 is definite (`buildingDefensiveBonus`). Applying the terrain and size percentages to that base is an inference.
- **Airstrip/Airbase defence, SAM and SDI percentages:** Civ III has no percentage values for these (airfields give nothing, SAM is air value 8, SDI is a 75% intercept chance), so Freeciv applies.
- **AD-6 (slot 0 = human):** a code-design question that no game source can answer.

Decoder, parser and JSON: `/private/tmp/claude-501/s/965067134029/scratchpad/biq/` (scratch). Consider committing a cleaned-up extractor and fixtures so these values become test-checked.

### Manual cross-check (`manual.pdf`, 126 pages, text extracted with PDFKit; not a definite source)

- **Agrees with the definite sources:** Walls give +50 in towns of size ≤6, against ground attacks only, and do nothing at size 7 or above (p.~141 and the City Defenses section). Coastal Fortress is +50 against naval attacks. Rush jobs cost 4× gold per remaining shield. Seafaring gives a "reduced chance of sinking". Great Lighthouse: "Galleys travel safely in Sea squares", +1 naval move.
- **Adds no numbers** for the sinking odds, the corruption/waste formula, doubled rush cost at 0 shields, or pollution magnitudes. Corruption and waste are described only qualitatively (government type plus distance to the capital, lowered by WLTKD, the Forbidden Palace and Secret Police HQ).
- **Conflict:** the manual's wonder table says the Great Wall "Doubles the defense bonus for all your Walls". The Conquests Civilopedia (5134) says it acts as Walls in every city on its continent. Under AGENTS.md the Civilopedia wins, but the sources conflict, so confirm with the owner.

### External search results, checked against definite data (2026-12-10)

The source was a web research report (`~/Downloads/civilization_iii_conquests_v1_22_game_mechanics_research.md`). Every claim it makes rests on forum tests or editor inspection, so none is definite under AGENTS.md. Each claim below was checked against the BIQ, the Civilopedia and the current code.

| Topic | Search claim | Check | Verdict / proposed owner decision |
|---|---|---|---|
| Sinking | 50% normally, 25% for Seafaring, same in Sea and Ocean. Astronomy or the Great Lighthouse make Sea safe; Navigation or Magnetism make Ocean safe. No difficulty, HP or Harbor modifier | The tech and wonder gates match the Pedia (TECH_Astronomy 6273, TECH_Magnetism 6395, Galley 3355-3357) and the BIQ (`safeSeaTravel`). `sea_hazard.rs` **already implements exactly this** | Keep. Record 50/25 as an owner exception (measured, not definite) |
| Rush cost at 0 shields | Doubles (8 gold per shield). No other surcharge; wonders can't be gold-rushed | Matches `buildings.rs:106`. Multiple independent forum sources | Keep. Record as an owner exception |
| Corruption | Medium confidence. Mostly the pre-C3C formula, and internally inconsistent: it gives a 95% cap, then a 90% base cap with −10 per building | The code already has the 90 cap with −10 per Courthouse/Police, ×0.5 distance per building and the rank curve. The search adds terms the code lacks (Commercial +0.25 OCN, government OCN bonus, ×1.25 when not connected) but at medium or low confidence | **Not settled.** Keep the code as provisional. Make only the two changes that definite data supports: AI uses the game difficulty percentage (DIFF), and Feudalism uses the same distance factor as Monarchy (same GOVT corruption class) |
| Pollution | A Civ III model, not civ2civ3: building pollution is the sum of BIQ `pollution` values, population pollution is pop − 12, and Recycling and Mass Transit reduce each pool to 1 | Partly consistent with the BIQ (the per-building `pollution` values, the `reduceBldgPollution` and `removePopPollution` flags) and the Pedia ("large city populations"). **Refuted:** "Solar Plant shares the Reduces Building Pollution flag". In the BIQ, Solar Plant has only `replacesOtherWithThisTag`. The tile-spawn chance is unknown | Owner choice: switch to the BIQ-driven Civ III model (spawn chance provisional), or keep civ2civ3. Recommendation: switch, since the BIQ values exist and the current code ignores them |
| Great Wall | Conquests gives free Walls in towns on the same continent and ×2 against barbarians. "Doubles City Defenses" was removed in C3C, and the manual describes vanilla/PTW | **Confirmed by the BIQ:** `gainOnContinent`=Walls, flags `doubleCombatVsBarbarians` and `touristAttraction`, no doubling flag; obsolete with Metallurgy | Settled by definite data. Replace the Freeciv +50 in `effect_table.rs:367` |
| Defence stacking | All bonuses add together. Walls and Civil Defense stack in a town (+100) | Consistent with how the effect_table sums DefendBonus. Its terrain list (Marsh 25, Mountains 100) is **superseded** by TERR (Marsh 20, Volcano 80) | Accept additive stacking. Use TERR values |
| Bombard defence | Walls and Coastal Fortress are **separate targets** with bombard defence 8. Buildings and citizens use 16 × (1 + terrain + size). Hit chance is B/(B+D) | The values match the BIQ. The current code instead *adds* Walls/Coastal +8 to the city's defence, uses Fortress −4, and has wrong terrain values | Owner choice: adopt the separate-target model (medium-high confidence, from TimBentley's debug-seed tests). Recommendation: adopt it |

## Remediation wave plan (owner decisions recorded 2026-12-10)

All four open decisions were approved and recorded in AGENTS.md ("Recorded exceptions: Conquests mechanics without a definite number"). Every stream must pass `cargo test` and `cargo clippy`, and a separate reviewer checks it against its findings before merge. Streams that run in parallel work in separate worktrees and touch disjoint files.

**Wave 1 (parallel, 4 streams)**
- **A: Gameplay bugs.**
  - AD-1: write promotions to both `veteran` and `veteran_level`.
  - AD-7: route every city removal through `remove_city_because`.
  - Fascism uses pop rush (GOVT `hurrying`=1) in `buildings.rs`.
  - Communism draft limit is 2 in `draft.rs`.
  - The AI uses the game difficulty percentage, and Feudalism uses Monarchy's distance factor (`economy/ruleset.rs`).
  - Each fix gets a regression test.
- **B: Boundaries.** B1 facade construct/load/save methods and narrowing `pub use sim::*`; B2 `cached_settlement_choice` moves onto `Drive`; B4 `layering_tests.rs` checks facade-only imports.
- **C: Rules data.**
  - Commit the BIQ extractor and GOVT/RULE/DIFF/WSIZ/BLDG fixtures (`tests/fixtures/civ3_*_records.json`).
  - R4: building culture comes from one source.
  - R5: growth thresholds come from the granary table.
  - effect_table: Coastal Defense +50 against naval attacks; Great Wall becomes Walls on its continent plus ×2 against barbarians (remove the +50 row); delete the Tribal/Federation/Fundamentalism rows and their loader whitelist.
- **D: Docs.** The stale `src/rules`/`src/sim` paths, FREECIV_AI_ALGORITHM_AUDIT links, ARCHITECTURE_EVALUATION status and size drift, SIMULATION_STATE facade sentence, and docs/README index.

**Wave 2 (one sequential stream, mobility and combat)**
- DRY-2: one 8-way `is_safe_ocean`, and repoint the test.
- DRY-1: one `can_refuel_at`.
- DRY-4: AI/PF attack legality reads class flags.
- DRY-5, DRY-6 (river crossing), DRY-9, DRY-10.
- R1: the AI defence estimate reads effect_table; fix `Base::defense_bonus`.
- R2: bombard defence follows the recorded separate-target model, with TERR values and river.
- Also audit the other `movement_is_cardinal` uses for the same ISO|HEX assumption.

**Wave 3 (parallel after wave 2)**
- **Pollution:** the Civ III model, driven by the BIQ `pollution` values.
- **Government data:** R6 moves hurry method, draft limit, MP limit and corruption class into `NativeGovernment` with BIQ citations; R3 moves the provisional waste parameters into civcraft-rules.
- **Data modeling:** AD-2/3/4/9/11/12, R8, R10.
- **Test fixtures:** ORG-4.
- **File splits:** ORG-1/3/6/7/8/10, after the wave-2 edits land.

**Wave 4 (each gets its own design plan first)**
- AD-5: typed IDs.
- AD-6: viewer vs human-controlled.
- AD-8: human view state off `Tile`.
- B5: subsystem ordering.
- ORG-9: `client/` structure.

## Wave 5 follow-ups (2026-12-10, `wave5/followups`)

Small leftovers not covered by waves 1-4. Status lines are under B6 (espionage gate), AD-4 (typed extra and tech flags), DRY-8 (one AI rating divider, one attack power) and AD-1 (one rank-to-level mapping).

### Aircraft scenarios that failed on the wave-1 base (293d7c3c)

Measured with release `headless_sim`, lean reports. The two aircraft scenarios that fail on 293d7c3c are **air-counter-defense** and **air-warfare**, at the turn counts AGENTS.md documents for them (6 and 10 turns) and at all three seeds:

| Scenario (turns) | 293d7c3c (42/7/99) | 8743ecfa (42/7/99) | wave 5 (42/7/99) |
|---|---|---|---|
| air-counter-defense (6) | fail/fail/fail | pass/fail/fail | pass/fail/fail |
| air-counter-defense-control (6) | pass/pass/pass | pass/pass/pass | pass/pass/pass |
| air-warfare (10) | fail/fail/fail | fail/fail/pass | fail/fail/pass |
| air-warfare (30, default) | pass/pass/fail | fail/fail/pass | pass/pass/pass |

Both failures are AI production choices, not rule defects:

- **air-counter-defense** fails `defender_built_or_queued_counter_air`: the AI observes the enemy air raids (`enemy_air_raids_observed: true` from the first turn) but every city keeps choosing Modern Armor in the offensive stage (`military.production_decision`: military want about 8,900-10,600, `grave_danger` 6-9), so no SAM Battery, Mobile SAM, Flak or CAP fighter is queued within 6 turns.
- **air-warfare** fails `ai_produced_air_or_counter_air`: offensive land wants (Tank/Modern Armor, about 1,850-6,060) outbid Bomber wants (about 1,000-2,350) and counter-air throughout the window. At the default 30 turns it passed on 293d7c3c only because Rome captured German cities, which lowered its land wants; since the civilization-trait commit e75a7266 no city changed hands in 30 turns at seed 42. After the AD-1 veterancy change Germany queues counter-air and the 30-turn run passes at all three seeds again; the documented 10-turn run still fails at seeds 42 and 7.

AGENTS.md says AI counter-air responds only to observable threats; it gives no weight. No Conquests source and no Freeciv rule says how a city should trade an offensive unit against a counter-air unit, so this is an AI-weighting judgment. **No AI weights or scenario checks were changed; the question is with the owner.**

modern-combined-arms (`loaded_army_engaged`, seed 42, 30 turns) has failed since merge 4217204a, although both parents pass: `assign_ai_city_defenders` keeps the pre-loaded Roman Army as the defender of (18,22) for all 30 turns (`army_dispatch_counts {city_defender: 30}`). It still fails after the AD-1 change. Civ III lets Armies defend, and no definite source says whether the AI should garrison one, so this is also an owner question.

At the default turn count (seed 42) 21 scripted scenarios fail both on 293d7c3c and on 8743ecfa (for example harbor-trade-route, which the docs run with `--turns 1`). They were not checked one by one; they appear to need their documented `--turns` values.

### Status (2026-12-10, wave 6): the registered suite at seed 42

Done on `wave6/scenarios`. A scenario whose checks are written for a fixed window now carries that length (`Scenario::new(...).turns(n)`, read by `headless_sim` when `--turns` is absent; an explicit `--turns` still wins). Lengths come from the docs: border-land-claims 2, border-reinforcements 75, campaign-state-presets 2, the four city-governor shock arms 1, culture-wide-vs-tall 40, government-situation-disorder 4, harbor-trade-route 1, naval-ship-combat 1, religion-ai-culture 3, religion-ai-missionary 5, religion-ai-saturated-spread 8, religion-competition 2, the four religion-diplomacy cases 1, space-victory 110 and space-industrial-loss 150 (their deadlines), trait-campaign 20, wartime-upkeep-shock 25. No check was changed. `scripts/run-scenarios.sh` builds once, runs all 82 scenarios (generated-ai excluded) and exits non-zero on a failure.

Result at seed 42: **71 of 82 pass** (was 61). The ten that only needed their length now pass: culture-wide-vs-tall, government-situation-disorder, the three religion-ai effectiveness/missionary runs, religion-competition and the four religion-diplomacy cases. modern-combined-arms and air-warfare also pass at their defaults on this base. **Eleven fail at their documented lengths too**, all at seeds 7, 99 and 83 as well except where noted. Each was narrowed by building release `headless_sim` at first-parent commits; none is a plain bug that can be fixed without a rule or AI judgment, so all are owner questions:

| Scenario: failing check | Since | Cause |
|---|---|---|
| harbor-trade-route: `harbor_trade_forms_on_first_turn`; campaign-state-presets: `presets_trade_route` | 4afa95c1 (via merge 0bc2e8c2) | Per-city trade routes were disabled deliberately (Civ III). Both checks assert a route that can no longer exist. |
| border-land-claims: `unseen_tiles_are_claimed_and_revealed` | civ3/remaining merges (3db32a2d..81fd6a69) | Only the precondition fails: owned tiles now reveal their neighbours (`build_observer_sight_layers` stamps every owned tile at radius² 2), so every tile of the radius-3 shape is already known before the expansion. The claim-and-reveal observations themselves pass. |
| city-governor-food-shock: `human_governor_food_shock_response`, `..._no_intervention_needed`; city-governor-unrest-shock: `human_governor_unrest_response` | Civ III tier 1-2 merges (6b437557..3db32a2d; most likely the economy/mood commit 502468fc) | Under the new mood rules the size-4 food-shock city on bare grassland cannot both feed itself and avoid disorder (three workers riot; two leave food at -2), so the governor finds no feasible arrangement and releases the city at setup, before the shock. The size-5 unrest city likely hits the same wall (not probed). The fixture premises no longer hold. |
| space-industrial-loss (seeds 42 and 83, 150 turns): three checks | Civ III tier 1-2 merges (6b437557..3db32a2d) | At seed 42 the game ends on turn 10 by the same early capitulation as space-victory. At seed 83 the Roman seat wins the space race on turn 32 before the contender has built any part, so the industrial loss never happens. Passes at seed 7. **Resolved on `wave7/no-tech-upkeep`** (see the wave 7 status below): the check now requires the contender to win, and it passes at seeds 42, 7, 83 and 99. |
| space-victory (seed 42, 110 turns): two checks | after 81fd6a69 | The war ends on turn 9 by capitulation and the game ends on turn 10 ("One independent civilization remains"), before any part. Passes at seeds 7 and 83. **Resolved on `wave7/no-tech-upkeep`** (see the wave 7 status below): the check no longer accepts a Roman ship, and the contender wins at seeds 42, 7, 83 and 99. |
| trait-campaign (20 turns): `matched_campaign_turns` | 4afa95c1 (gold rushing limited to Paid Labor governments) | **Fixed on `wave7/ai-pop-rush`.** The failing clause was `rushes 0/0`: both arms are in Despotism, which cannot gold-rush, and the AI only ever bought with gold. The owner decided the AI hurries with population under forced labor (AGENTS.md "AI pop-rushing"); custom policy in `agents/advisors/advisor_pop_rush.rs`. Now Rome pop-rushes two Archers and Korea two Settlers; passes at seeds 42, 7 and 99 (rushes 2/2). The early game over (Militaristic Rome takes France's only city, turn 10) is a legitimate end the check already accepts. |
| naval-ship-combat (1 turn): `naval_combat_defender_sunk` | c0f2a6a0 (Conquests submarine invisibility, merged in 07438df6); not mapgen | The elite Submarine moves but does not attack the 1-HP Battleship: the all-AI Battleship moves first, cannot see the Submarine and explores away, and the hunter rightly declines to chase a faster ship opening the range. **Fixed by fixture** (7509e158): the Battleship sits in the idle human slot and is marked as having moved last turn, so it stays on station without regenerating. |
| wartime-upkeep-shock (25 turns): `solvent_empire_loses_income`, `shock_restores_research` | d790b7b6 (mid-war government churn removed); the old pass was a government-churn coincidence | Projected income drops to -1 but the treasury (131) never records a deficit turn, and research is not restored by turn 25. Underneath, all three Republic cities started in civil disorder (AI base content 2, no happiness buildings), the AI revolted to Communism (three turns of Anarchy), the city manager turned the size-12 revenue city into taxmen and starved it, and the research baseline was a one-turn 90%-science spike; at seeds 7 and 99 income was already -9 before the shock. **Fixed by fixture** (7509e158 records the immediate post-loss deficit; `wave7/upkeep-shock` restages the economy without rule changes): irrigated roads with a river valley for the revenue city, Make_Content buildings so every city is orderly with all citizens working and no martial law, Communism (the AI's own choice, no war weariness), and capital/frontier upkeep the revenue city subsidises. Before/after projected income is +17/-4, research dips to 9 and recovers on turn 7; `shock_restores_research` now compares against the mean of the four pre-shock turns (rounded up) instead of one turn. Seed-independent; passes at 42, 7 and 99, also with technology upkeep zeroed. |
| border-reinforcements (seed 83, 75 turns): `reinforced_offensive_recovers_and_captures` | before 69f168a2 (2026-11-20) | No capture after reassessment at any seed checked. |

### Status (2026-12-10, wave 7): no technology upkeep and the space scenarios

Done on `wave7/no-tech-upkeep` (owner decision recorded in AGENTS.md). Civ III has no technology upkeep, so the civ2civ3 per-city upkeep is gone and gross science goes to the current advance. Removed with it: `TechnologyUpkeepStyle`, `upkeep_style`, `upkeep_divider`, the two `Tech_Upkeep_Free` effects, and the negative-research technology loss the upkeep fed (`tech_loss_*` settings, the `upkeep` technology source). Research can no longer go negative. The AI tax manager takes the native zero-upkeep path, AI funding no longer guards against research debt, and AI technology valuation drops the upkeep-pressure discount (daidiplomacy.c skips it under `TECH_UPKEEP_NONE`). Headless `science_output` is now `{turn, science}`; the research-history scenario has three checks (its upkeep-loss check went with the mechanic). The save layout is unchanged.

The two space checks now require the contender (Greece, player 1) itself to win the space race: space-victory's `space_builds_full_ship_and_wins` no longer accepts a complete Roman ship, and space-industrial-loss's `space_wins_after_industrial_loss` no longer accepts any game over.

With upkeep gone and the old fixture, the contender still lost every run (8 of 8 at seeds 42, 7, 83 and 99): it researched Space Flight (first part on turns 18-24) but stalled at eight parts on Superconductor while the Roman seat, which started knowing every advance, finished its ship on turns 36-54. The contender's science was starved, not misdirected: the staged empire is insolvent (projected income -223 gold at 80% science on turn 1, from the building upkeep of ten fully built cities), so the funding layer moved science to 0-20% to refill reserves; meanwhile the all-plains map let it found about 42 new cities by turn 38 (seed 42), which raised the reserve target. At the base (12473871, with upkeep) the contender won only space-victory at seed 7; Rome won the other seven runs.

Fixture re-staging: `space_victory_campaign` now gives Rome the same technologies as the contender (every advance but Space Flight and Superconductor). The premise, a late-game industrial contender two advances from the race under frontier pressure, is unchanged; Rome no longer starts with a head start in the race itself. Rome still races (up to eight parts), but the contender's ten-city industry wins: space-victory on turns 70, 70, 84 and 75 and space-industrial-loss on turns 70, 90, 87 and 76 (seeds 42, 7, 83, 99), with the frontier guarded each time. No other gameplay rule changed.

Suite at seed 42: **78 of 82 pass** (79 on 12473871 in the same run). space-industrial-loss now passes; trait-campaign and wartime-upkeep-shock still fail as before. Two air scenarios fail:

- air-warfare `ai_produced_air_or_counter_air` (seed 42 only; passes at 7, 83 and 99). On the base, Germany's 45-bulb upkeep exceeded its 17-bulb output, so on turn 1 it lost Advanced Flight to upkeep; that dropped its space program, and it then queued Mobile SAMs and settlers. Without upkeep it keeps every advance and its space program, and in 30 turns builds only Modern Armor and Barracks. The base pass relied on the upkeep loss. Whether a space-committed AI under air attack should build counter-air is an AI question for the owner. **Resolved on `wave8/air-naval`** (see the wave 8 status below): an AI fault, not a space-program question.
- air-counter-defense `defender_built_or_queued_counter_air` (seed 42) is seed-sensitive on both commits: it fails at three of seeds 42, 7, 83 and 99 on the base (7, 83, 99) and on this branch (42, 7, 99). **Resolved on `wave8/air-naval`** (same cause as air-warfare).

General play: the split-baseline 60-turn runs at seeds 42, 7 and 99 are identical apart from the renamed science fields, because three free advances per city covered every early-game upkeep. At 200 turns seed 42 is identical, and seeds 7 and 99 diverge within noise (97 v 95 and 100 v 104 known advances in total). Upkeep only bit in the staged late-game scenarios (army-combat, air-warfare and nuclear-warfare, which now differ, and the space race).

### Status (2026-12-10, wave 6 integration)

`wave6/integration` merges, in order, `wave6/scenarios`, `wave6/typed-ids` (AD-5 pass 3), `wave6/view-state` (AD-8 passes 2-3) and `wave6/control-mode` (AD-6 pass 2) onto b1d2de03. The conflicts were mechanical: view-state's fixture setters and `human_sees_at` reads kept with typed-ids' `UnitId`/`CityId` signatures, and control-mode's seat predicates (`is_viewer`, `computer_answers_for`) kept with the typed signatures. One semantic fix: the governor-retention list in borders.rs is now `Vec<CityId>`. The AD-6 ratchet ceiling is 12 (control-mode's 14 minus the two comparisons AD-8 pass 3 removed). The golden save is view-state's (176_002 / 0xc8bb_5845_c30f_8561); typed ids and `ControlMode` encode like the old fields, so it needed no regeneration. Split-baseline against b1d2de03 differs only in air-warfare and matches the control-mode bombard commit (8939fbe3) exactly, so the bombard fix is the only gameplay change. The scenario suite is unchanged at seed 42: 71 of 82 pass, with the same eleven failures listed above.


### Status (2026-12-10, wave 7): AI pop-rushing

Done on `wave7/ai-pop-rush` (base 12473871). Owner decision "AI pop-rushing" (AGENTS.md): under a forced-labor government (Despotism, Feudalism, Communism, Fascism; GOVT `hurrying` = 1) the AI now hurries with population. `spend_ai_population` (`agents/advisors/advisor_pop_rush.rs`) runs after gold spending on the same cached choices; the rules (`pop_rush_cost`, whip resentment) are unchanged and the policy is custom: see `docs/FREECIV_GAMEPLAY_PORT_PLAN.md` for the limits. `production.rushed` now carries `citizens` (0 for gold), so scenario and analytics rush counts include pop rushes. Six unit tests cover the decision rules.

Scenario suite at seed 42: **81 of 82 pass** (the base binary at 12473871 passes 79: trait-campaign, space-industrial-loss and wartime-upkeep-shock fail). trait-campaign is fixed (also at seeds 7 and 99); space-industrial-loss now passes by a changed campaign, not a targeted fix; wartime-upkeep-shock still fails (another branch). An earlier draft that let any threatened defender cut a city deeply made space-victory fail (a 5-citizen Mobile SAM rush, Greek victory with Rome at war); deep cuts are now limited to an undefended city with an attacker one turn away, as in the gold spender's emergency override.

Split-baseline against 12473871: seed 7 (60 turns) and nuclear-warfare are identical; seed 42, seed 99, army-combat (Archers pop-rushed on turns 21-22) and air-warfare (Tanks and Modern Armor under a forced-labor government) changed; all four scenarios still pass. 150-turn runs at seeds 42/7/99 (base → new): first AI hurry moves from turn 109/101/104 to 47/91/58; pop rushes 21/3/4 (all Despotism except 3 Feudalism at seed 99), gold rushes 13/17/15 → 14/13/26; disorder city-snapshots 5/14/8 → 5/16/4 (no rise); total population at turn 150 138/120/143 → 110/114/114 and cities 38/32/41 → 36/34/37. Most of the population drop comes from changed wars rather than the sacrifices themselves (21 citizens at seed 42): at seed 42 the Inca stay in Despotism, pop-rush Horsemen and destroy America (score 272 → 286, units 29 → 55), where in the base they spent 30 turns in Anarchy.

### Status (2026-12-10, after the wave 7 merge b378bc02): barbarians in two staged fixtures

Done on `wave8/shock-borders`. The combined wave-7 merge failed two scenarios that passed on their branches. Both were barbarian uprisings on the open all-grassland fixture maps, whose timing the merge's AI pop-rushing (and the changed random draws that come with it) shifted; neither is a rule or sim bug.

- **wartime-upkeep-shock** `shock_preserves_units_and_frontier` (seed 42; 19/21 defended turns). Korea pop-rushed two Settlers on turn 82 and a third on turn 86 and spread to eight cities by turn 92, including Cheju at (14,14) north of the frontier. A barbarian uprising spawned four Warriors at (10,10) on turn 97 and took Cheju on turn 100; the frontier city's garrison went out to retake it (`guard` dispatches), so the frontier stood empty on post-shock turns 20-21. Korea recaptured Cheju on turn 103 and the garrison returned.
- **border-contests** `staged_culture_stays_exact` (seed 7; seed 99 failed it before the merge too, and on b378bc02 also fails `equal_culture_goes_to_older_city`). Barbarians took a staged city: at seed 7 Rome's capital on turn 94 and then the staged Neapolis (6,30) of the older-Korea pair on turn 110; at seed 99 the staged Korean Namp'o (4,26) on turn 91. A captured city restarts its culture (as border-city-loss asserts), so the staged values no longer held.

**Fixed by fixture**: `WorldBuilder::barbarians` sets the game-setup barbarian level, and both fixtures (wartime-upkeep-shock, and all three border case studies through their shared `prepared` world) now play with `Barbarians::None`. The scenarios' premises do not involve barbarians: the shock's only enemy is the staged Roman front, and the border case studies stage every culture value and city loss themselves. No rule or check changed; the alphabetical 25-advance list of wartime-upkeep-shock was left as it is, since the Roman front stayed quiet at every seed tried.

Verification: both scenarios, border-land-claims and border-city-loss pass at seeds 42, 7, 99 and 83 (wartime-upkeep-shock also at 1, 2, 3, 5 and 11). Suite at seed 42: **80 of 82 pass**; the two failures are air-warfare and air-counter-defense, the open owner questions above. Split-baseline against b378bc02 matches exactly (air-warfare fails identically on both sides).

### Status (2026-12-10, wave 8): counter-air and port defence

Done on `wave8/air-naval` (base b378bc02). Two AI faults, no rule change and no scenario check changed.

**Counter-air (air-warfare `ai_produced_air_or_counter_air`, air-counter-defense `defender_built_or_queued_counter_air`): AI bug.** The native `assess_danger` port never sees Civ III aircraft: Bombers have attack 0 (bombard only), so `is_military` drops them, and fixed-wing units have no tile route, so Jet Fighters drop out too. Freeciv counts aircraft as danger and lets `dai_reevaluate_building` raise the SAM; here only the custom `air_defense_production_choice` responds, with wants of about 320-480. That choice sits in the military slot before the offensive advisor, whose Modern Armor wants were 10,000-38,000, and when offence was weaker the Barracks training swap (the Barracks had been bombed away) or Settlers at the domestic maximum (750) replaced it. Germany's space program was not the cause: its cities were not in the space plan when they chose. Fix: a city bombed within three turns that has no SAM Battery, no tile AA unit and no air-superiority fighter is under an *unanswered* air attack (`city_under_unanswered_air_attack`). Its counter-air want is raised above the domestic maximum (750 + 20 x threat, below the 1000 emergency), and, as daimilitary.c skips attackers in severe danger, offensive advice and the training swap no longer replace it. Once any counter-air is present the normal wants apply. Rome now queues a SAM Battery the turn after the first raid. **Revisited in wave 9** (below): the danger assessment now counts aircraft as Freeciv's does; the unanswered-raid rule is still needed and stays.

**Port defence (naval-second-wave `port_holds_against_counterattack`, seed 7): AI bug, not the fixture.** The single DEFEND_HOME Marine in the captured port attacked an adjacent Knight, won, and with `occupychance` 100 advanced onto its tile, leaving the city empty; the other Knight retook it two turns later. Freeciv's `dai_military_rampage` raises the adjacent threshold toward the movement threshold by `occupychance` ("the dangers inherent in occupychance"); `ai_military_rampage` had dropped that line. It is restored, so at the campaign's 100 a city defender or bodyguard attacks only targets that clear the movement threshold. The unit test that expected a defender to kill an adjacent 1-HP Cannon and walk back now asserts that it holds the city.

Verification: each of the three scenarios passes at seeds 42, 7 and 99 at its default length, and air-counter-defense(-control) at 6 and air-warfare at 10 turns (the AGENTS.md lengths) pass at all three seeds (base: 0/3 and 1/3). Suite: seed 42 81/82 (base 79; wartime-upkeep-shock fails on both), seed 7 81/82 (base 79), seed 99 81/82 (base 80; border-contests fails on both at 7 and 99).

General play: split-baseline against b378bc02 is identical for the 60-turn seeds 42/7/99, army-combat and nuclear-warfare; only air-warfare changed (it now passes; 8 cities at the end instead of 6). Across the suites, reports changed only in the air scenarios at seed 42; at seed 7 also modern-combined-arms, naval-second-wave, space-victory and space-industrial-loss (all still pass; the contender still wins on turn 70), and at seed 99 modern-combined-arms and naval-second-wave.

### Status (2026-12-10, wave 9): the danger assessment counts aircraft

Done on `wave9/air-danger` (base 6a41818f). Owner decision (no Civ III source, so Freeciv governs): the AI's danger assessment counts aircraft, as Freeciv's `assess_danger` does. Details and Freeciv references are in [FREECIV_AI_ALGORITHM_AUDIT.md](FREECIV_AI_ALGORITHM_AUDIT.md) ("Aircraft and bombard units in the danger assessment").

- **Counted units.** As `utype_acts_hostile` plus the bombard fallback of `assess_danger_unit`: any unit with an attack or a bombard strength, so Bombers, Stealth Bombers, Catapults, Cannons and Artillery now count, and fixed-wing fighters no longer drop out for lack of a tile route.
- **Mapping.** A fixed-wing aircraft is rated by its veteran bombard strength (it never attacks directly); a zero-attack unit likewise. Its arrival is step distance / operational range (Freeciv's move rate, refuelling ignored as in the reverse danger map), on the three-turn horizon. Combat rules are unchanged.
- **Observation.** Under the recorded aircraft exception an aircraft counts only while its owner can be seen or has raided or intercepted the city's owner in the last 12 turns.
- **Buildings.** `dai_reevaluate_building` now raises the SAM Battery's domestic want from air danger each turn (`danger_defense_building_choice`). City Walls and Coastal Defense keep only the existing military wall path: also porting their domestic side built 30 City Walls in space-industrial-loss at seed 42 and moved the contender's victory from turn 70 to 90, failing `space_replaces_lost_production`.
- **Wonder city.** As `dai_consider_wonder_city`, only grave danger (an occupier within a turn) bars a city, not any threat within a turn.

**Stopgap re-evaluated: kept.** The faithful assessment sees the raiding bombers, but bombers can never take a city, so they add danger without urgency or grave danger. Freeciv's answer is then a domestic SAM want (about 65 in the aviation unit test, never above the domestic maximum of 750) and daimilitary.c's severe-danger skip of offensive advice does not apply. With `city_under_unanswered_air_attack` removed, air-counter-defense failed `defender_built_or_queued_counter_air` and air-warfare failed `ai_produced_air_or_counter_air` at seeds 42, 7 and 99: the bombed Roman cities kept their 10,000+ Modern Armor offensive choice. Keeping only the severe-danger part (no lift above the domestic maximum) passed, but only because new cities' first defenders happened to be Mobile SAMs; the bombed cities built Settlers instead of a SAM Battery. Both parts stay, now documented as CivCraft policy rather than a stand-in for a missing danger count.

Verification: `SEED=42/7/99 scripts/run-scenarios.sh` 82/82 at each seed; air-counter-defense(-control) at 6 and air-warfare at 10 turns pass at all three seeds; `scripts/check-rust.sh` and the client clippy pass.

General play: split-baseline against 6a41818f is identical for the 60-turn seeds 42/7/99, army-combat and nuclear-warfare; only air-warfare changed (still passes; Rome chooses Settlers 4 times instead of 10 and ends with 3 cities instead of 5, 6 in all instead of 8). In 200-turn campaigns the runs diverge at turns 136, 115 and 125 (seeds 42, 7, 99), when Catapults start counting as danger. Base → new: cities 34/38/52 → 40/47/54, City Walls built 16/26/29 → 25/29/36, Catapults built 30/15/11 → 9/14/14. At seed 42 America collapses (9 cities → 3) while the others grow; seed 7's Romans were already nearly destroyed (3 → 1 cities).
