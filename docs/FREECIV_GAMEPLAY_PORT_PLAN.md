# Freeciv gameplay port

## Objective

Evolve CivCraft into a Rust implementation of Freeciv gameplay using one
Freeciv ruleset baseline and selected Civ III content and artwork. The ruleset
and engine behavior are the sole gameplay authority; Civ III source data is
retained only for explicitly mapped content and artwork.

The initial and only Freeciv ruleset baseline for this effort is
`data/civ2civ3/`. Do not mix in `classic` or another Freeciv ruleset to fill
gaps. Create and maintain a CivCraft-owned ruleset derived from that baseline
so changes can be tuned, reviewed, and authored without editing the reference
checkout.

## Authority and preserved content

| Concern | Authority |
|---|---|
| Gameplay algorithms and rule interpretation | Freeciv source at the pinned revision below |
| Initial settings, effects, requirements, actions, and defaults | A CivCraft-owned copy/derivative of the pinned `civ2civ3` ruleset |
| Units and their retained campaign identities and artwork mappings | Civ III: Conquests source catalog in `data/rulesets/civcraft/content/units.toml`; Freeciv rules govern behavior |
| Buildings and their campaign identities and source values | Civ III source-derived catalog in `data/rulesets/civcraft/content/buildings.toml` |
| Technology tree and advance identities | Compiled Civ III source-derived catalog in `crates/civcraft-rules/src/rules/technologies.rs`, loaded by `crates/civcraft-rules/src/rules/research.rs`, with source gaps recorded explicitly |
| Original unit, terrain, resource, and other selected game art | Civ III source assets and existing asset mappings |

Freeciv ruleset fields still provide the schema through which retained content
interacts with mechanics. Map Civ III records into that schema; do not replace
them with Freeciv's unit, building, or technology content. If a required
mechanic value is absent from Civ III content, take it from the pinned
`civ2civ3` ruleset as an explicit Freeciv-derived setting, not as a claimed
Civ III value.

### Recorded exception: Great Leaders

Great Leader creation and use follow Civ III. `AGENTS.md` records the current
rules, with the design in
`docs/superpowers/specs/2026-11-17-great-leader-design.md`.

### Recorded exception: custom espionage

On 2026-11-18 the owner confirmed that the existing CivCraft espionage model is
intentional. Preserve its player-to-player assets, missions, risk tiers and AI
execution. Diplomat/Spy map-unit identities remain omitted; normal diplomacy
continues to follow the pinned Freeciv mechanics except for first contact below.

### Recorded exception: peaceful first contact

The owner requested Civ III-style peaceful first contact on 2026-11-18.
Regular civilizations now meet at Peace with the existing low initial trust;
no common ally is needed. Trade and friendly relations build trust through the
existing model. Barbarians and other `No_Diplomacy` players remain hostile.
Established treaties and wars, including those in saved campaigns, are retained.
This intentionally overrides Freeciv's `get_default_diplstate` default of War;
other treaty, attitude, and war mechanics retain the pinned authority.
The headless `peaceful-first-contact` scenario covers initial status, trust,
trade, attack legality, explicit war, contact refresh, and barbarians.

The diplomacy parity follow-up restores civilian armistice exemptions, physical
first-contact initialization, contact-gated effect embassies, map valuations,
unknown owned city offers, multiple Advance clauses, and phase-begin AI actions.
Campaign format 0x2B appends pending extra technology clauses while retaining
readers for 0x26–0x2A. Pending offers expose all technologies in the treaty UI.

### Proactive diplomacy policy exception

The owner authorized a broader diplomacy AI policy on 2026-11-18. Peaceful
nonallies and allies can proactively buy, sell and exchange technology; allies
are not excluded by the legacy potential-enemy filter. Shared reservation
values consider all eight verified Conquests traits, research goals/progress,
wartime needs, existing gold reserves plus upkeep, and security of military
and victory technology. Values and cadence are editable in `default_diplomacy()` (`crates/civcraft-rules/src/rules/policies.rs`).
This supersedes the AI proposal/technology valuation parity claims below.
The treaty engine still checks prerequisites, ownership, funds and clause
legality before applying transfers. City/map clauses and custom espionage retain
their existing implementations. The `proactive-trade` headless scenario covers
an allied cash purchase, budget protection, priorities, security and conservation.

The owner also authorized shared strategic priorities across AI advisors. The
read-only assessment in `sim/agents/ai_strategy.rs` combines verified traits with the
nation's projected solvency, contacted living enemies, active preparations and
actual spaceship investment. Content strategy weights influence research wants,
the shared trade valuation, tax reserves, routine rush spending and optional war
planning. Economic recovery postpones discretionary wars; emergency defense,
revenge and ally obligations retain their existing paths. Research availability,
switching penalties, rate caps and treaty legality remain unchanged. This
supersedes the corresponding advisor policy parity claims below, not their
underlying mechanics. The `shared-strategy` scenario exercises these priorities.

The owner authorized relationship memory and diplomatic coordination as the
next AI policy phase. Completed mutual technology exchanges build commerce;
joining an existing ally's war builds loyalty; unjustified pact breaches build
grievance. Directional scores are bounded, credited with cooldowns and gradually
decay. They influence attitude, canonical trade margins, military export/alliance
caution and discretionary war targets. Supporting an ally's war is exempt from
the custom breach penalty and that beneficiary's native third-party incident
penalty. Other native incident consequences and treaty legality remain;
the Senate gates were removed (Civ III has no Senate). Campaign format 0x2D
appends this memory to 0x2C's governor schema;
older supported campaigns load with neutral history. The `relationship-memory`
scenario validates actual AI exchanges, ally support and betrayal handling.

The next owner-authorized AI policy phase adds needs-based negotiations through
existing treaty clauses. Allied aid is limited to an AI recipient's concrete
operating or urgent-defense cash shortfall, capped against a solvent donor's
surplus; donors retain reserves and do not assist while preparing their own war.
Map purchases/exchanges use marginal transferable knowledge and shared canonical
values, with trait priorities and export/leakage caution. This supersedes native
map valuation policy (including zero receiver value), not map transfer mechanics.
Recovery value from own deficits or currently visible military disadvantage can
offset native peace reluctance; a reluctant counterpart may require affordable
compensation. This supersedes corresponding AI pact valuation policy, while
progression, ally commitments, legal clauses and atomic execution remain.
Alliances share no vision (the standing Alliance pact was removed on
2026-12-09); Right of Passage is the only access clause.
All proposals reuse the persisted pair cadence, preserve pending human offers
and require human approval. The three `diplomatic-*` scenarios cover normal
campaign execution rather than directly invoking the advisors in their setup.

The owner requested a funding correction after multi-seed validation showed
that mapping all ongoing wars to the native war-footing tax flag suppressed
science even with funded treasuries. `ai_economy/funding.rs` now starts from the
literal native tax calculator with science-first discretionary allocation, then
uses bounded actual-output forecasts to cover upkeep, a shared cash cushion,
and concrete preparation/urgent-defense purchases. Routine purchases retain
their spending reserve; urgent purchases retain their emergency override.
Refills have a configured horizon rather than an unlimited war-duration cash
preference. Ordinary reserve refills may not create research debt. This is AI
policy under the existing exception; engine tax caps, city output formulas,
upkeep debt settlement and the original 64 native tax vectors remain unchanged.
The `wartime-funding` scenario covers funded war, purchases, upkeep, urgent
defense and a read-only forecast.

Forced-labor governments (Despotism, Feudalism, Communism, Fascism: Conquests
GOVT `hurrying` = 1) cannot buy with gold, so the AI hurries with population
instead (owner decision "AI pop-rushing", 2026-12-10). The costs are the Civ III
rules in `pop_rush_cost` (one citizen per 20 missing shields) and the 20-turn
whip resentment; which cities and builds are hurried is custom policy in
`agents/advisors/advisor_pop_rush.rs`, run after gold spending on the same
cached city choices and ordered like Freeciv's `dai_spend_gold`: defenders for
undefended cities with an attacker one turn away first (the gold spender's
emergency override), then defenders for threatened cities and combat units
(strength above 1) while at war or preparing for one, then Settlers and Workers (under the gold spender's founder
limits), then improvements. Only cities of size 3 or more are hurried
(improvements: size 5); a routine hurry keeps the city at size 2 (a founder at
size 1 after it is built, as natural completion does), keeps resentful
citizens to at most half the city, uses at least half of the last citizen's
shields and saves at least three turns. No hurry may leave the city in
disorder or starving, judged on the city as the city manager would rearrange
it after the sacrifice. The emergency defender may cut the city to size 1 and
ignores the resentment, waste and turns-saved limits. Pop rushes emit the
same `production.rushed` event as gold rushes, with `citizens` set.

## Pinned reference

- Freeciv checkout: `../reference/freeciv`
- Pinned revision: `3efab1385e792dd367e955aee538bafd5ccadd05`, the checked-in
  submodule commit. The port was originally based on
  `9ff184b6eb128ca636c7ad6269e27aa959600006`, which code and fixtures still cite.
  The 14 upstream commits between them were reviewed: no `data/civ2civ3` ruleset
  file changed. The logic changes are a goods-less city crash fix in trade routes
  (`9853e97a07`) and AI settler evaluation cleanup (`9d0461dad0`); the goods-less
  case is guarded in `crates/civcraft-sim/src/sim/finance/trade_routes.rs` but not yet verified against the
  new code. Citations to `9ff184b6` remain valid for the unchanged rule data.
- Ruleset: `../reference/freeciv/data/civ2civ3/`
- Engine implementation: principally `../reference/freeciv/common/` and
  `../reference/freeciv/server/`
- Ruleset files in the pinned checkout: `actions.ruleset`,
  `buildings.ruleset`, `cities.ruleset`, `effects.ruleset`, `game.ruleset`,
  `governments.ruleset`, `nations.ruleset`, `styles.ruleset`,
  `techs.ruleset`, `terrain.ruleset`, and `units.ruleset`.
- Effective Lua hooks also include `data/default/default.lua`, inherited by
  the ruleset: hut enter/frighten, city transfer (partisans), disaster
  notification, and unit-loss notification. `civ2civ3/parser.lua` is an
  optional Lua helper for `luadata.txt`; it does not parse `.ruleset` files.
  `civ2civ3/script.lua` connects `city_destroyed` (creates Ruins and removes
  Maglev and Railroad) and `map_generated` (places terrain labels using game
  randomness). Freeciv resolves missing ruleset files by whole file through
  the `data/default/` fallback; it does not merge missing sections or values
  into a selected ruleset file. These observable hooks and lookup semantics
  must be accounted for in the Rust port; their exact implementation strategy
  is part of the ruleset/script compatibility design.

When updating the reference revision, review the ruleset and source changes,
record the new full commit here, and refresh affected behavior comparisons.
The reference checkout is for implementation behavior; it does not supersede
the Civ III content sources above.

## Architecture constraints

The port must fit CivCraft's existing Rust organization rather than turn the
simulation into a monolith or mirror Freeciv's C directory tree mechanically.

- Keep rule definitions and catalogs under `crates/civcraft-rules/src/rules/` and
  `data/rulesets/`; keep state transitions in the owning `crates/civcraft-sim/src/sim/` subsystem.
- Preserve the `Simulation` authority, `Command`/`ClientSimulation` boundary,
  client view types, and presentation layer. Gameplay rules must not move into
  UI code.
- Add shared ruleset concepts in small cohesive modules (for example,
  requirements, effects, actions, and settings). Subsystems should query those
  shared services instead of reimplementing effect or requirement evaluation.
- Keep one authoritative implementation for each calculation. Remove or route
  duplicate forecast, validation, and execution paths through shared logic
  where they currently risk drifting.
- Keep subsystem logic modular. Extend the existing city, movement, combat,
  research, diplomacy, and AI modules instead of creating a single rules engine
  file. Split modules when a responsibility becomes cohesive and independently
  understandable.
- Preserve explicit ordering, stable IDs, deterministic iteration, and random
  stream boundaries where Freeciv behavior depends on them.
- Keep Civ III source-specific content mapping at the data/adapter boundary;
  do not scatter unit or building identity checks through unrelated systems.
- Old saves need not stay loadable. A persistent state change still needs an
  intentional save-version decision.

## Status

The planned port, from the ruleset data model through AI and endgame, was
completed for the single-player campaign. The work log is in git history. Each
change to a mechanic should keep its row below current.

## Subsystem comparison ledger

| Subsystem | CivCraft implementation path(s) | Freeciv source / ruleset inputs | Port decision or mapping |
|---|---|---|---|
| Turn and calendar | `crates/civcraft-sim/src/sim/turn.rs`, `crates/civcraft-sim/src/sim.rs`, `crates/civcraft-sim/src/sim/science/research.rs`, `crates/civcraft-sim/src/sim/io/save.rs`, `crates/civcraft-sim/src/sim/politics/score.rs`, `crates/civcraft-sim/src/sim/urban/spaceship.rs` | `server/srv_main.c::end_turn`, `begin_turn`, `check_for_game_over`; `common/calendar.c::game_next_year`; `common/game.h` victory defaults; `server/settings.c`; `civ2civ3/game.ruleset`, `effects.ruleset` | Calendar uses `Turn_Years` and `Slow_Down_Timeline` through the shared evaluator; selected ruleset victory flags gate Allied and Space Race checks, while core Civ III Culture victory is checked at game-over unless the player turned it off. Player elimination counts surviving units or cities. End-turn order follows `srv_main.c::end_turn`: barbarians, migrations, disasters, achievement cohorts, climate/environmental changes, diplomacy/calendar, then game-over checks. AI last activities precede city processing; AI first-activity planning follows the next score refresh, unit activity, movement refresh, and visibility. World Peace remains disabled. The Freeciv-only Plastics slowdown has no Civ III technology mapping and stays inactive by explicit source-catalog decision. Team/scenario victory and configurable turn-limit settings remain outside the single-player campaign. The campaign ends by score after 540 completed turns at the project owner’s request, matching the Civ III standard campaign turn count. |
| Map and topology | `crates/civcraft-mapgen/src/mapgen.rs`, `crates/civcraft-mapgen/src/mapgen/temperature.rs`, `crates/civcraft-mapgen/src/mapgen/terrain.rs`, `crates/civcraft-mapgen/src/mapgen/placement.rs`, `crates/civcraft-mapgen/src/mapgen/rivers.rs`, `crates/civcraft-rules/src/rules/engine_rules.rs`, `crates/civcraft-rules/src/world/topology.rs` | `server/generator/height_map.c::make_pseudofractal1_hmap`, `gen5rec`, `height_map_to_map`; `server/generator/mapgen.c::make_land`, `make_relief`, `make_terrains`, `make_rivers`, `make_river`, `add_resources`, `make_huts`; `server/generator/temperature_map.c::create_tmap`; `server/generator/mapgen_utils.c::pick_terrain`, `smooth_water_depth`; `server/generator/startpos.c::get_tile_value`, `create_start_positions`; `common/extras.c::rand_extra_for_tile`; `common/city.h::CITY_MAP_DEFAULT_RADIUS_SQ`; `common/map.c::rand_map_pos_filtered`; `server/gamehand.c`; `server/generator/mapgen_topology.h`; `common/terrain.h`, `common/map.h`; C2C3 `game.ruleset` and `terrain.ruleset` | Genesis is the default for new games. The Fractal option ports Freeciv's recursive midpoint field, land mask, temperature, relief, terrain selection, ocean-depth assignment, rivers, resource/hut placement, and DEFAULT+FRACTAL start placement, adapted to X-wrap and bounded-Y topology. Civ III terrain/resource identities and yields are the explicit content adapter; C2C3 Swamp maps to Civ III Marsh. The derivative records engine defaults for steepness 30, wetness 50, specials 250, and huts 15. Freeciv's up-to-three map attempts use fresh gameplay-stream seeds and failed start searches retain their draws. The `map_generated` label hook's conditional draws are reproduced; its cosmetic text is not stored or rendered. The post-generation ocean-only polar boundary remains a CivCraft presentation override. |
| Visibility and map knowledge | `crates/civcraft-sim/src/sim/environment/observed_map.rs`, `crates/civcraft-sim/src/sim/mobility/pf_actions.rs`, `crates/civcraft-sim/src/sim/agents/exploration.rs`, `crates/civcraft-sim/src/sim/politics/diplomacy/observer.rs` | `common/vision.c`, `common/map.c`, `common/requirements.c`; `units.ruleset`, `effects.ruleset` | Unit/city radius, `vision_layer`, terrain/base bonuses, and map/city reveal use shared ruleset effects and requirements. Hidden units use C2C3 Main/Stealth/Subsurface layers and the radius-squared-2 detector cap. Pathfinding, exploration, observer checks, and map refresh share the same sight helpers. CivCraft's X-wrap/bounded-Y distance is the topology adaptation. Unit sight comes from the native Conquests rules: units with the Radar flag see radius-squared 8, all others 2. |
| Random streams | `crates/civcraft-rules/src/random.rs`, `crates/civcraft-mapgen/src/mapgen.rs`, `crates/civcraft-sim/src/sim.rs`, `crates/civcraft-sim/src/sim/io/save.rs`, `crates/civcraft-sim/src/sim/science/research.rs` | `utility/rand.c`; `server/srv_main.c::init_game_seed`; `server/generator/mapgen.c::map_fractal_generate`; `server/plrhand.c::shuffle_players`; `server/techtools.c::init_tech`; `server/gamehand.c::init_new_game` setup/start allocation | The full caller seed remains the CivCraft world ID; the Freeciv gameplay stream uses its low 32 bits and draws a separate 31-bit map seed. One map stream covers fractal, terrain, river, water-depth, resource, and hut passes. Map retries draw fresh seeds from the restored gameplay stream, and failed start-position searches retain consumed draws. Start allocation uses the gameplay stream; the `map_generated` label hook and 511-call player-slot shuffle are followed by per-player random research initialization, then the game identifier (32 draws bounded by 64) and unrestricted start-list shuffle. The start-list shuffle uses CivCraft's deterministic generated order because Freeciv's hash input order is process-address dependent; Civ III roster identity remains fixed. |
| City output and citizens | `crates/civcraft-sim/src/sim/finance/economy.rs`, `crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`, `crates/civcraft-sim/src/sim/finance/economy/city_mood.rs`, `crates/civcraft-sim/src/sim/finance/economy/city_manager.rs`, `crates/civcraft-sim/src/sim/urban/cities.rs`, `crates/civcraft-sim/src/sim/urban/citizens.rs`, `crates/civcraft-sim/src/sim/urban/migration.rs`, `crates/civcraft-sim/src/sim/finance/trade_routes.rs` | Pinned `common/city.c`, `common/aicore/cm.c`, `common/traderoutes.c`, `server/cityturn.c`, `server/citizenshand.c`; selected `game.ruleset`, `cities.ruleset`, `terrain.ruleset`, `resources.ruleset`, `roads.ruleset`, `specialists.ruleset`, `effects.ruleset` | Complete for city-local C2C3 output, waste, luxury/tax allocation, specialists, base/building/martial mood, growth settings, worker management, foreign nationality cohorts, and the selected migration algorithm. Civ III-only catalog entries without C2C3 counterparts remain explicit mappings with no invented C2C3 yields. Trade-route pairs persist; route income, C2C3 eligibility/capacity/replacement checks, illegal-route cancellation, and live turn creation feed city output. Creation uses the explicitly selected CivCraft road/rail/Harbor-connected adapter; it has no Caravan actor, delivery bonus, or creation RNG. The city view does not yet display route partners. |
| Production and upkeep | `crates/civcraft-sim/src/sim/urban/cities/production.rs`, `crates/civcraft-sim/src/sim/finance/economy.rs`, `crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`, `crates/civcraft-sim/src/sim/unit/upkeep.rs`, `crates/civcraft-sim/src/sim/urban/buildings.rs` | Pinned `server/cityturn.c::update_city_activity`, `city_populate`, `city_distribute_surplus_shields`; `server/plrhand.c::update_national_activities`; `common/city.c::city_support`, `city_total_impr_gold_upkeep`; `common/unit.c::unit_upkeep_cost`; selected `game.ruleset`, `buildings.ruleset`, `units.ruleset`, `effects.ruleset`, `cities.ruleset` | Complete for production/growth order, building relief, city free support, per-unit raw/net food/shield/gold upkeep, military unhappiness, missing-upkeep actions, and City/Mixed/Nation accounting. Civ III unit/building identities and values remain authoritative content; the C2C3 unit-economics crosswalk only supplies mechanics and upkeep data. |
| Research and government | `crates/civcraft-sim/src/sim/science/research.rs`, `crates/civcraft-sim/src/sim/politics/government.rs`, `crates/civcraft-sim/src/sim/agents/government_advisor.rs`, `crates/civcraft-rules/src/rules/research.rs`, `crates/civcraft-sim/src/sim/politics/tech_trade.rs` | `common/research.c::research_allowed`, `research_update`; `server/techtools.c::init_tech`, research/technology transfer; `server/plrhand.c::handle_player_change_government`, `update_national_activities`; `common/unit.c::unit_upkeep_cost`; selected `game.ruleset`, `techs.ruleset`, `governments.ruleset`, `effects.ruleset`, `units.ruleset`, `cities.ruleset`, `actions.ruleset` | Complete for Civ III BIQ research prerequisites plus Freeciv research progression, selected-ruleset government availability/effects/revolutions, unit upkeep, and technology exchange/loss. There is no technology upkeep (Civ III; owner decision 2026-12-10), so the civ2civ3 per-city upkeep and its negative-research technology loss are not ported. The government desirability advisor reads the selected `Revolution_Unhappiness` effect. Revolution and research turn logic use the shared ruleset/effect model; Civ III content identities and tech graph stay authoritative. |
| Movement and actions | `crates/civcraft-sim/src/sim/mobility/movement.rs`, `crates/civcraft-sim/src/sim/mobility/movement/`, `crates/civcraft-sim/src/sim/mobility/pf_actions.rs`, `crates/civcraft-sim/src/sim/commands.rs`, `crates/civcraft-sim/src/sim/mobility/normal_paths.rs`, `crates/civcraft-sim/src/sim/agents/exploration.rs`, `crates/civcraft-sim/src/sim/agents/workers.rs`, `crates/civcraft-sim/src/sim/unit/action_rules.rs`, `crates/civcraft-sim/src/sim/unit/movement_rules.rs` | `common/movement.c::unit_move_to_tile_test`, `can_step_taken_wrt_to_zoc`; `common/map.c::tile_move_cost_ptrs`; `common/unit.c::get_activity_rate`, `tile_activity_time`; `common/actions.c`; `common/aicore/pf_tools.c`; `server/advisors/autoexplorer.c`; `actions.ruleset`, `units.ruleset`, `terrain.ruleset`, `effects.ruleset` | Complete: C2C3-backed action requirements, movement costs and legality, transport roles, worker extras, exploration and ZOC are routed through shared ruleset adapters. Civ III catalog identities and X-wrap/bounded-Y topology remain explicit mappings/adaptations; the compact base model retains one represented underlay when pillaging. |
| Combat and military | `crates/civcraft-sim/src/sim/military/combat.rs`, `crates/civcraft-sim/src/sim/mobility/aviation.rs`, `crates/civcraft-sim/src/sim/mobility/aviation/paradrop.rs`, `crates/civcraft-sim/src/sim/military/nuclear.rs`, `crates/civcraft-sim/src/sim/unit/veterancy.rs`, `crates/civcraft-sim/src/sim/unit/unit_recovery.rs`, `crates/civcraft-sim/src/sim/unit/combat_rules.rs`, `crates/civcraft-sim/src/sim/urban/cities.rs`, `crates/civcraft-sim/src/sim/military/partisans.rs` | Pinned `common/combat.c::win_chance`, `get_defender`, `get_total_attack_power`, `get_total_defense_power`, `get_modified_firepower`, `get_virtual_defense_power`, `is_stack_vulnerable`; `common/actions.c`; `common/scriptcore/api_game_methods.c::api_methods_city_inspire_partisans`; `server/unithand.c`, `server/unittools.c`, `server/citytools.c`, `server/maphand.c`; selected C2C3 `game.ruleset`, `actions.ruleset`, `units.ruleset`, `terrain.ruleset`, `cities.ruleset`, `effects.ruleset`, inherited `data/default/default.lua::_deflua_make_partisans_callback` | Complete for selected C2C3 combat, conquest, stack resolution, bombardment, air actions, nuclear actions, hitpoint recovery/attrition, veterancy, and the inherited conquest partisans callback under the Civ III content mapping. Ruleset requirements/effects drive action eligibility and formulas; Civ III catalog identities/values and CivCraft's city-radius/topology mapping remain explicit adaptations. |
| Diplomacy and trade | `crates/civcraft-sim/src/sim/politics/diplomacy/`, `crates/civcraft-sim/src/sim/politics/tech_trade.rs`, `crates/civcraft-sim/src/sim/urban/cities.rs`, `crates/civcraft-sim/src/sim/finance/trade_routes.rs`, `crates/civcraft-sim/src/sim/unit/action_rules.rs` | `server/diplhand.c`, `server/plrhand.c`, `server/srv_main.c`, `server/techtools.c::tech_transfer`; `common/diptreaty.c`, `common/traderoutes.c`, `server/maphand.c::give_citymap_from_player_to_player`; C2C3 `actions.ruleset`, `effects.ruleset`, `game.ruleset` | Technology exchange, contact, pacts, offers, multi-City/multi-Map clauses, war expiry, treaty map sharing, and route income/lifecycle use Freeciv rules. Adding a City clause shares the requesting player's known tiles inside that city's effective radius if the counterpart does not currently see the center. Route creation uses the user-selected connected-road/Harbor CivCraft adapter. Espionage is CivCraft's own model (see the exception above); no Diplomat/Spy units are added. There is no trade-route partner display in the city view. |
| Culture, borders, migration, and conquest nationality | `crates/civcraft-sim/src/sim/urban/culture.rs`, `crates/civcraft-sim/src/sim/environment/borders.rs`, `crates/civcraft-sim/src/sim/urban/citizens.rs`, `crates/civcraft-sim/src/sim/urban/migration.rs`, `crates/civcraft-sim/src/sim/urban/cities.rs` | Civ III Conquests culture thresholds, audited building-rate table, and age model; Freeciv `common/borders.c::tile_border_source_radius_sq`, `tile_border_source_strength`; `server/cityturn.c::city_migration_score`, `do_city_migration`, `check_city_migrations_player`; `server/citizenshand.c::citizens_convert_conquest`; `server/maphand.c::map_update_border`, `map_claim_border`; C2C3 `cities.ruleset`, `effects.ruleset`; inherited default Lua | Core culture rates are explicit `culture_per_turn` data in `content/buildings.toml` and match the Civilization III Complete manual for the seven cultural improvements, all 29 Great Wonders, and ten listed Small Wonders. The Conquests-added Secret Police HQ is 0 culture per turn per the CivFanatics Conquests data list; non-Conquests C2C3 Wonder extras are 0 in the core model. Each source doubles after 1,000 campaign years; borders expand at 10/100/1,000/10,000 culture using CivCraft's existing distance metric. Captured cities reset local culture and credit old points to the former owner's permanent ledger; occupiers receive no output from captured cultural buildings, while original builders resume on recapture without the age bonus. Unless the player turned it off, cultural victory is won by one city at 20,000 culture or an empire at its map-scaled target with at least twice the runner-up's culture. City-flip capture is deferred. Existing C2C3 claimability and map topology remain explicit adaptations. Migration uses C2C3 effects plus Freeciv engine defaults; capture nationality conversion is zero in C2C3. |
| AI | `crates/civcraft-sim/src/sim/agents/ai.rs`, `crates/civcraft-sim/src/sim/agents/ai_traits.rs`, `crates/civcraft-sim/src/sim/agents/ai/city_defense.rs`, `crates/civcraft-sim/src/sim/agents/advisors/`, `crates/civcraft-sim/src/sim/agents/government_advisor.rs`, `crates/civcraft-sim/src/sim/finance/economy/city_manager.rs`, `crates/civcraft-sim/src/sim/agents/workers/`, `crates/civcraft-sim/src/sim/agents/settlement_ferries.rs`, `crates/civcraft-sim/src/sim/politics/diplomacy/` | Pinned `ai/default/daicity.c::dai_manage_cities`, `resolve_city_emergency`, `contemplate_terrain_improvements`, `dai_set_defenders`; `daidomestic.c` worker/founder advice; `daitech.c`, `daieffects.c`; `daidiplomacy.c`; `server/advisors/advdata.c::get_government_wants`; `server/advisors/autoworkers.c`; C2C3 `[default_traits]`, `effects.ruleset`, `buildings.ruleset`, `units.ruleset` | C2C3-backed government and trait values, selected research-effect scoring, redundant/solvency sales, emergency tile reclaim, Worker production advice, source-pattern road planning, local-site ferry demand, defender reservations, and ruleset-driven attitude are implemented using the Civ III campaign catalog. Tax management already matched the selected model and needed no logic change. Civ III Settlers remain founders; Freeciv Spy and Diplomat roles remain unmapped. The ally-patience source branch is unreachable, so no new saved patience state or breakup policy is introduced. |
| Climate and disasters | `crates/civcraft-sim/src/sim/environment/climate.rs`, `crates/civcraft-sim/src/sim/environment/disasters.rs`, `crates/civcraft-sim/src/sim/environment/pollution.rs`, `crates/civcraft-sim/src/sim/unit/action_rules.rs` | `server/srv_main.c::update_environmental_upset`; `server/cityturn.c::check_disasters`, `apply_disaster`, `place_pollution`; `server/maphand.c::climate_change`; `common/map.c::terrain_surroundings_allow_change`; C2C3 `game.ruleset`, `effects.ruleset`, `terrain.ruleset` | Climate results and eligibility read C2C3 terrain records/parameters. The Civ III topology adapts eight neighbor slots and bounded-Y edges; contamination remains CivCraft's boolean mapping. Disaster frequencies, requirements, effects, and contamination placement use selected ruleset data. Civ III content identities are retained for buildings and terrain. |
| Villages and spaceship | `crates/civcraft-sim/src/sim/environment/villages.rs`, `crates/civcraft-sim/src/sim/urban/spaceship.rs`, `crates/civcraft-sim/src/sim.rs`, `crates/civcraft-sim/src/sim/turn.rs` | inherited `data/default/default.lua::_deflua_hut_enter_callback`; `common/spaceship.c::next_spaceship_component`; `server/srv_main.c::end_turn`, `check_for_game_over`; `server/spacerace.c::do_spaceship_place`, `spaceship_arrival`, `spaceship_arrived`; engine `BARBARIAN_ONSET` default | Hut rewards use the C2C3 14-way distribution, adapted to Civ III unit identities. Barbarian onset is the engine default (turn 60). AI ship placement/launch follows last activities before production; arrival is evaluated after end-turn calendar advance. Tied arrival ordering is an explicit CivCraft adaptation. |
| Score and victory | `crates/civcraft-sim/src/sim/politics/score.rs`, `crates/civcraft-sim/src/sim/urban/achievements.rs`, `crates/civcraft-sim/src/sim/turn.rs`, `crates/civcraft-sim/src/sim/urban/culture.rs`, `crates/civcraft-sim/src/sim/io/save.rs` | `server/score.c::calc_civ_score`, `get_civ_score`; `server/srv_main.c::check_for_game_over`, `begin_turn`; `common/achievements.c::achievement_check`, `achievement_plr`; C2C3 `game.ruleset`, inherited default Lua | Score inputs are snapshotted at begin-turn (including citizen population); unit built/killed counters remain live as in Freeciv. Achievement definitions and thresholds come from selected ruleset records; claims use stable rule names and culture accrues to player history. Game-over order follows Freeciv with single-player campaign adaptations. Culture victory ignores the C2C3 victory flag, uses core Civ III Conquests rules and can be turned off on the setup screen. |

## Validation standard

- Pin the Freeciv source and ruleset revision for every comparison fixture.
- For formulas and isolated transitions, compare exact outputs with a small
  reference harness or source-derived vectors.
- For randomized mechanics, compare distributions and random draw/order
  behavior where the port intends deterministic parity; record unavoidable
  differences explicitly.
- For turn-level behavior, compare resulting state across deterministic
  scenarios, including boundary cases and interactions with the preserved
  Civ III catalogs.
- Keep gameplay validation separate from UI/presentation validation. Client
  changes should consume simulation outputs through existing client views.
- Do not mark a mechanic complete solely because it has a passing test. Its
  expected behavior must trace to the pinned Freeciv implementation and
  `civ2civ3` configuration.

## Scope assumption

This port covers the playable single-player campaign in CivCraft. Freeciv's
network protocol, multiplayer server administration, graphical clients, ruleset
editor, and general mod-pack distribution are excluded unless added as a
separate approved scope item. The ruleset data model is still designed to allow
editing and creating CivCraft rulesets.
