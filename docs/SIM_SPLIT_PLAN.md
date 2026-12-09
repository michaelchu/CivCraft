# Splitting the `sim` module and `Simulation` struct (plan)

Measured on 2026-12-09 (main 1d67b416 plus the façade and accessor commits): `Simulation` has 44
fields. Non-test files touching each field (via `self.`/`game.`/`sim.`):

| reach | fields |
| --- | --- |
| everywhere (60–131 files) | players 131, cities 118, units 105, map_wrap 82, turn 66, trace 62, tiles 60, ai 60 |
| broad (10–42) | diplomacy 42, civilization_count 25, goto_orders 24, list_order 16, year 14, space_race 13, nation_scores 13, game_over 13, game_rules 12, city_records 11, religion 10, completed_wonders 10 |
| narrow (≤9) | random, notifications, ids, governors, observed_map, visual_events, trade_routes, global_advances, visibility_refresh, conquests, caches, year_0_hack, world_seed, volcanoes, recon_revealed_tiles, outbreaks, climate, human_build_preferences, government_adoptions, game_result, founder_phase, built_units_for_human, map_seed |

So a crate split is not the next step: the "world" (players/cities/units/tiles/map)
is read by nearly every rule and AI module, and AI (`ai`, advisors, 7.5k + 4.8k LOC)
mutates the same state the rules do. The split has to go through owned sub-states
first, then module groups, and only then crates.

## Steps (each one behavior-neutral, checked by the seed-42 60-turn report)

1. **Done — root cleanup.** `sim.rs` holds only module wiring, the struct, its
   constructor and accessors; the combat-odds helpers and start-shuffle RNG helpers
   moved to `combat_rules` and `random_state` (re-imported, callers unchanged).
2. **Group the narrow fields into owned sub-states**, following the existing
   `caches::QueryCaches` / `ai::AiState` pattern (private storage, typed methods):
   - `Campaign` setup: world_seed, map_seed, civilization_count, game_rules (C5 made
     these accessor-only outside sim; ~40 internal refs).
   - `Calendar`/outcome: turn, year, year_0_hack, game_over, game_result.
   - `HumanSide`: human_build_preferences, built_units_for_human, governors.
   - `Presentation`: visual_events, notifications, recon_revealed_tiles.
   - `WorldEvents`: volcanoes, climate, outbreaks, conquests.
   Each is one commit; the save schema already maps fields explicitly
   (`save/schema.rs`), so field moves must keep encoded bytes identical (add a
   save round-trip byte test before the first move).
3. **Directory grouping without visibility changes.** Move the ~104 flat `sim/*.rs`
   files under subsystem folders (`world/`, `rules/{movement,combat,cities,economy,
   research,diplomacy,religion}`, `ai/{advisors,strategy,…}`, `presentation/`,
   `client/` = client_api + client_views, `io/` = save + trace + observation).
   Use `#[path]`-free real moves plus `pub(in crate::sim)` where a module now sits
   one level deeper. Do it one folder per commit so rebases stay mechanical.
4. **Cut the AI off from raw state.** Give advisors/AI a read-only `WorldView<'_>`
   (players, cities, units, tiles, map) plus an explicit action sink, the same way
   `ClientSimulation` and `Drive` already bound the client and scenarios. Count
   `self.<field> =` writes in `ai*`/`advisors` first; move writes behind rule methods.
5. **Then crates.** Once AI only sees `WorldView` + actions: `civcraft-sim-core`
   (model, rules, turn, save) and `civcraft-ai` (ai, advisors, governors' planning),
   with `client_views`/`ui_review` either staying behind the `client`/`review` façades
   or moving to a `civcraft-sim-client` crate. The façade modules from A2 become the
   crates' public APIs, so consumers do not change.

Risks: random-stream order (any reordering of rule calls changes reports — keep
moves textual), save byte layout (step 2), and parallel branches touching sim.rs
(do steps 2–3 when few other branches are open).
