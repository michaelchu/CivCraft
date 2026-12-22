# Simulation state and derived caches

`Simulation` owns the live campaign. Its systems currently share that state;
cache extraction is incremental, with each owner defining its keys and lifetime.

## Saved routes and deadlines

Format 0x4D appends `Simulation::explorer_paths` and `turnless`. An
Explore stack holds at most 256 direction bytes (1–8), next step last.
The temporary open queue only lasts for the target search. The Turnless
clock keeps tick, partial elapsed time, speed, pause state and pending
events. Prior formats restore empty stacks and no clock. See the
[trace and scheduling API](civ3-rules-audit/routes-prices-and-timers.md).

A [Turnless session](civ3-rules-audit/movement-refusals-and-sync.md#using-the-peer-api)
keeps its roster, readiness samples and outbox in memory. A pending
interval change stays on the saved queue. Loading an authoritative
snapshot requires reconnecting all participants.

## Campaign calendar

[The calendar](../crates/civcraft-sim/src/sim/state/calendar.rs) owns the
year schedule, year labels and the advance of the turn counter. The turn
orchestrator still advances diplomacy first and clears reconnaissance after
the date changes. Scoring and volcanoes use the same schedule as the clock.

A campaign saves the signed turn counter, signed year and year-zero correction
bit in their original fields. A transition landing on year zero displays
1 CE and sets the bit. The next advance counts from zero using the new turn's
interval, including after reload. Passing from a negative year directly to
a positive one needs no correction. Imagined campaigns copy all three fields.

## World and entity mutation

The calendar can advance independently of the spatial caches. World and
entity storage still share mutation paths across several systems.

| Change | Owner and related state |
| --- | --- |
| Terrain | [Terrain work](../crates/civcraft-sim/src/sim/environment/terrain_work.rs) updates planted forest history, cancels affected work and checks stranded units when land changes to water or back. Movement queries must use the changed tile descriptors. |
| Unit membership | [Unit lifecycle](../crates/civcraft-sim/src/sim/unit/unit_lifecycle.rs) registers spawns. [Transport losses](../crates/civcraft-sim/src/sim/mobility/movement/transports.rs) can remove cargo along with a carrier. Preserve unit iteration order and validate cached row hints after removals. |
| City membership | [City rules](../crates/civcraft-sim/src/sim/urban/cities.rs) handle founding and removal. Removal releases support, preserves culture and clears unit home references. City row hints must be checked against the surviving IDs. |

Any storage split must preserve the visibility refresh points and cache
lifetimes below. The desktop invalidates its own projections before dispatch
because even a rejected order can update state.

## Query caches

Reconstructible query memoizations live with their owners. Their storage is
private, and simulation systems use typed lookups rather than borrowing the cache
maps. `state/caches::QueryCaches` (the `Simulation::caches` field) holds the
entity row indexes and derived city summaries. The research cache is a private child of
`science/research`, held in the `Simulation::research_cache` field, so only that
module can insert computed results. The movement cache
(`pf_actions::MovementCache`) is a zero-sized handle to process-wide static
tables; it stores nothing per campaign. `Simulation::clear_query_caches` clears
the per-campaign stores.

| Cache | Validity and invalidation |
| --- | --- |
| Unit and city row positions | A cached position is checked against the current collection and persistent ID on every lookup. Reordering, removal and insertion repair stale hints lazily. Missing IDs are not permanently cached. |
| City summaries | Corruption and conversion share owner lists, capitals, administrative centers and city culture totals. The key includes the city collection stamp, map geometry and player count. A mutable city borrow or clone changes the stamp. Corruption scans directly on the first query after a city write. A repeat query with the same stamp uses the summaries and sorts each owner's ranks on demand. |
| Research eras and prerequisite paths | Each owner's exact known-technology list is the key. A change clears both era and path results together. |
| Movement nativeness and step costs | Keys include the complete movement tile descriptors, unit class and applicable policy flags. Rule data is immutable for the campaign process; changed inputs select different entries. |

Clones may share immutable summaries until the next lookup checks the stamp.
Query caches are omitted from the explicit save schema. Loading a campaign
clears this group after validation and restoration; later queries repopulate it.
Cache population or clearing must preserve encoded campaign bytes and future
turn results.

## Agent city views

`SeatView::cities` builds legal action menus for every owned city. A real
`SeatTurn` caches this list for its seat and returns a copy on each read.
`SeatTurn::apply` clears the cache before passing a command to the simulation,
including commands that may be refused. Each answer has its own cache. No
entry survives the callback, crosses seats or belongs to an imagined game.
The profiler counts actual builds under `agent.view.cities`.

## Worker decisions and routes

Classic worker assignments are durable decisions. A worker can already be
following a task even when it has no destination, and that affects its next
order. The [campaign format](SAVE_COMPATIBILITY.md) from 0x3F onward saves
these markers and restores live movement orders for all-computer games.

## AI planning caches

`sim/ai::PlanningCaches` owns the airfield sites, continent labels and enemy city
danger reused during one AI player's planning. Its storage is private; spatial
queries take live tiles and topology, and only advisors can populate enemy danger.

Planning starts and ends alongside list-order membership in one pair of helpers.
Airfields and continent labels are built lazily and discarded when that player's
planning finishes. Queries outside planning compute fresh data without retaining
it. Enemy danger starts caching later, at the unit-movement loop, and is discarded
at the same planning end. The danger cache stores only danger, urgency and grave
threat counts; garrison defense is still recomputed as units move.

These are transient phase snapshots, excluded from saves. Cloning preserves an
active planning context with independent cache storage. Ending planning on the
clone does not clear the original. Normal turn ordering and saved AI decisions
remain unchanged.

## Advisor caches and reinforcement routes

`sim/advisors::AdvisorCaches` owns advisor activation, spatial snapshots, typed
memoizations and threat-route lifetime. Systems cannot borrow its storage maps
or change activation flags directly. Location queries preserve native tile-list
order, and ordered unit lookups fall back to the live list when its revision
changes. Research class counts are immutable shared values, so their callers
do not hold a mutable cache borrow while evaluating effects.

The advisor pass starts by rebuilding locations and clearing threat routes and
invasion support. Other memoizations retain their existing selective lifetime.
A normal finish clears all advisor and threat data. Reinforcement uses a separate
finish: it drops locations and assessments before moving friendly garrisons,
retains hostile arrival routes during those moves, then explicitly clears routes.
Threat data is private to the threat evaluator; the owner controls its lifetime.

Settlement base maps, city spacing and virtual tile yields also serve the
worker/founder phase. Its city-count and phase-end invalidations go through the
same owner and clear only those maps. Clone storage remains independent, saves
omit the entire advisor-cache group, and loading starts with it inactive.

## Visibility refresh batching

`sim/observed_map::VisibilityRefresh` owns transient deferral, pending refreshes,
dirty render tiles and the scope handed to the next refresh. Its storage is
private and separate from `ObservedMap`, which holds saved player knowledge.

Movement orders open conditional batches and restore the prior state
with a batch token. Explore checks the updated view after each step. Nested paths retain the enclosing deferral; only returning
to an undeferred caller permits a pending flush. The owner coalesces dirty tiles
in map-index order, clears them when flushing and consumes the render scope once.
An empty scope remains distinct from an unscoped full refresh. Vision rules still
choose which tiles to mark, and the existing callers retain their flush timing.

Cloning copies pending work independently. Saving omits the batching state and
preserves remembered knowledge; loading starts with no deferral or pending work.

## Viewer seat and seat views

`Simulation.viewer` is the seat the client presents and commands (AD-6). It is
saved, a new campaign starts at `HUMAN`, and `viewer()` / `is_viewer` read it.
`set_viewer` moves it to another campaign seat. `observed_map::SeatViews`
(`seat_view.rs`) holds each seat's view by tile index: current sight, stealth
detection and the border owner last seen (AD-8). Only the viewer holds live
sight. The visibility refresh grants it to the viewer alone, and `set_viewer`
drops every seat's sight and refreshes. A seat presented for the first time
takes its remembered border owners from its observed-map snapshots. Remembered
owners are kept per seat, so they survive a change of viewer. Both fields are
saved. Load does not recompute sight, and it rejects a viewer that is not a
campaign civilization or a view keyed by a non-player. "Seen" is not stored:
it is `known_by[seat]`.

## Human notifications

`Simulation.human_notifications` holds five independent queues for completed
units, wonders, improvements, population limits and gained advances. City
production and research append notices. Each `ClientSimulation::take_*` method
drains only its own queue in insertion order. New campaigns, loaded campaigns
and imagined simulations start with empty queues. The save codec omits them.
The agent boundary test guards the whole field against direct writes.

## Desktop selection

[Selection](../src/client/game_state.rs) belongs to the desktop and is never
saved. Replacing a group keeps the first occurrence of each human unit in
input order. Active focus falls back to the first survivor when the requested
member is missing or no longer human. Clicking away can suspend focus while
keeping the group until the next sync. Selecting a group explicitly also
removes its members from the waiting and skipped sets.

City focus is independent. Opening city information manually puts the active
unit on the waiting list and clears the group. Founding a city advances to
the next unit first, then opens the deferred city view over that selection.
Closing the view leaves that unit ready for orders.

## Observation colors

`map_palette` provides graphics-independent RGB values for terrain and nations.
It retains normalized float channels to preserve existing renderer tints and
provides the same rounded RGB bytes used by minimap observations. Only the
client's color adapters construct Macroquad colors. The minimap snapshot contract
and desktop gating of PNG export remain unchanged.

## Climate

`sim/climate::ClimateState` owns the count of nuclear events so far and the
contaminated-tile counts from the last environmental update. Both are saved. The
save format keeps them in separate places, so the state is rebuilt from the two
parts on load. Saves before format 0x43 start with no nuclear events, and
saves before 0x44 with no Airfield having sent an airlift.

## Volcano warnings and outbreak reports

`sim/volcanoes::VolcanoState` owns the smoking volcanoes and the turns left
before each erupts. `sim/disease::OutbreakReports` owns the outbreaks the player
has not yet read, oldest first. Both are saved.

## Space race

The campaign saves each civilization's ship in player slot order. A new
civilization starts with an empty ship. To build parts, a civilization needs
an Apollo Program in one of its own cities. `Simulation::has_apollo` checks
those buildings. The old global completion flag occupies a retired save slot.

## List order and cargo order

`sim/list_order::ListOrder` owns the native player-list and tile-list ordering and
the order of units carried by each transport. Cargo order is derived: it is
rebuilt from the units' `transport` links and pruned of anything stale, and its
logic takes the unit slice rather than the whole `Simulation`. It is saved, but
the campaign schema keeps it as its own field beside `ListOrder`, so the encoded
bytes did not change when it moved inside the owner. Loading restores it through
`ListOrder::restore_cargo` and the load validation checks it.

## City records and movement orders

`sim/city_records::CityRecords` owns two maps keyed by persistent city ID: which
civilization founded each city, and how many turns each city has celebrated. Both
are saved in their existing fields. A removed city is dropped from both through
one `forget` call, and the border pass prunes celebration history for cities that
no longer exist.

`sim/goto_orders::GotoOrders` owns the destination tile of each unit that has a
movement order. Callers set, cancel and query orders by unit ID; the map itself is
private. The loader checks that the unit ID was issued and the destination
is on the map. All-computer campaigns resume orders for living units and
discard orphaned orders. Interactive games clear destinations on load.

## Narrow queries on owner types

When a `Simulation` method reads only one owner's state, it lives on that owner
and takes anything else (the turn, a city) as an argument. `DiplomacyState` holds pact,
war and alliance lookups, deal and income queries, embassy checks, vassal-group
queries and vision recipients. Methods that need the whole simulation stay put:
anything that evaluates effects or requirements through `player_effect`, reads
`trace`, `turn` or the map topology, or builds a context from `self`.

`Simulation` keeps one-line delegators for the hot predicates (`pact`, `at_war`,
`allied`, `contacted_pact`, `deals_between`, `vassal_master`) and for queries the
client or analytics call from outside `sim`. New callers inside `sim` may use
either form. Take care that an owner's `impl` block does not sit under a
`#[cfg]` that belongs to a neighbouring `impl Simulation` block, or builds without
that feature will not see its methods.

## Durable knowledge and scheduled decisions

`observed_map` contains remembered player knowledge and remains in campaign
persistence. Reconstructing it from the live world would reveal hidden information.
Its derived rendering indexes retain their existing restoration path.

A field named "cache" is not automatically disposable. For example,
`ai_government_cache` holds the turn a nation may review its government again and is explicitly
saved. AI memories, strategic commitments and list ordering also retain their
existing persistence contracts.

The trace collector already owns transient instrumentation and lifecycle/research
ledgers. It remains separate from both query memoization and saved knowledge.

Campaign entities (tiles, units, cities and players) still live directly on
`Simulation`; durable AI memory lives in `ai::AiState`. Further separation must
not treat remembered knowledge or scheduled decisions as disposable caches.

## Vassal agreements

`diplomacy/vassalage::VassalState` owns durable master–subject agreements and
negotiation cooldowns. Agreements store their start turn and original land
total; these cannot be reconstructed from current borders. Independence
eligibility history prevents duplicate transition events. Pending submission
clauses remain on existing treaty offers. All [supported layouts](SAVE_COMPATIBILITY.md)
store the vassal state in the campaign core.
Military access and compulsory one-way sight are derived from the agreements,
with remembered knowledge retaining its own lifetime. See [vassal states](VASSAL_STATES.md).

## Per-turn deals

`diplomacy/deals::DealState` is saved with the campaign. It holds the running
deals and each civilization's net income last turn, which caps the gold per turn
it can promise. Adding or ending a deal clears the advisor's memo of connected
resources, since imports count there.

## Module layering

Dependencies between the top-level modules point one way and contain no cycles.
`random`, `profile_schema` and `paths` depend on nothing; `world` (map types,
constants) builds on `random`. `rules` and `mapgen` build on `world` (`mapgen`
also on `random`), `world_setup` on `mapgen` and `world`, and `map_palette` on
`world` and `rules`. `sim` builds on `rules`, `world`, `random`, `map_palette`
and `profile_schema`; `tools` uses only `profile_schema`. `client`, `desktop`,
`scenarios`, `headless` and `analytics` depend on `sim` and nothing depends back
on them. The `ALLOWED` table in `src/layering_tests.rs` is the full list. Keep it that
way: a `world` or `rules` type that needs a `sim` value belongs one layer up, and
the engine must not spawn threads or name desktop-only modules. `sim` returns
the background turn as a job (`ClientSimulation::begin_background_turn`) and the
client decides where to run it. `src/layering_tests.rs` enforces this: it lists
every top-level module's allowed production dependencies and fails on a new edge
(and on an allowed edge that is no longer used). Tests and `#[cfg(test)]` items
may reach across layers. Add an edge to the list only when the dependency is
intended.

The client reaches the engine only through `ClientSimulation`, its commands and
the owned view and domain types that `sim` returns (`client_views`,
`presentation`); it does not read `Simulation` fields or call rule methods. The
crate root exports only its facades (`client`, `scenario` and the hidden,
desktop-only `review`), and the `client` facade does not export `Simulation`:
the desktop crate starts, loads, previews and autosaves campaigns with
`ClientSimulation::{new, new_chosen, load_campaign, load_save_summary,
write_campaign_payload}`. Only test code names `Simulation`, through the
`scenario` facade, and wraps it with `ClientSimulation::from_simulation`.
`src/layering_tests.rs` enforces both: other crates may name `civcraft_sim`
only through the facade listed for them in `SIM_FACADES` (tests may also use
`review`), and production desktop code may not name `Simulation`.

Inside `sim` the layering is much weaker. Modules rarely `use` one another;
they call each other's methods on the shared `Simulation`, so a `use` graph shows
almost no cycles while the call graph is one large cycle. Treat the owner types
above as the only enforced boundaries. `client_views`, `client_api`,
`presentation` and `ui_review` sit inside `sim` because they read its private
state: moving `client_views` out would need 15 core fields and about 45 rule
queries made visible crate-wide, or a read-only facade as wide as that surface.
They are presentation code, not engine rules, but they are the engine's
projection layer.

### Simulation folder order

The subsystem folders under `sim/` have a fixed order, lowest first: `state`
(entities, ids, caches, the static unit catalog and `unit_lookups`, and the
shared campaign kinds in `state/model`: `Government`, `Pact`, `TreatyMap`,
`Base`, `PillageTarget`, `Contamination`, `VictoryKind` and
`GovernorSettings`), `events` (the write-only
sinks `io/trace`, `io/lifecycle`, `io/military_observation`,
`io/research_observation`, and `presentation`), `unit` (unit rules, including
the `combat_rules` and `movement_rules` tables), `mobility`, `military`,
`environment`, `finance`, `science`, `urban`, `politics`, `agents`, `reports`
(`io/observation` and `io/save`, which read everything) and the root (`turn`,
`commands`, `headless`, `client_*`, fixtures and review code). `io` is split
because its sinks are used by every folder while observation and saves read
every folder.

`sim/layering_tests.rs` enforces the order for named paths. A folder may name
what sits at or below its rank; naming something higher (as `crate::sim::NAME`,
or as a `super::` path that reaches the sim root or the folder's group module)
must match a `BACK_EDGES` entry that says why. Each entry is a debt item:
removing the edge makes the entry stale, and a stale entry fails the test, so
the table only shrinks. A new folder fails until it is given a rank. The same
file keeps `GLOB_GROUPS`, the group files that still glob the sim namespace
with `use super::*;`. It is empty: no group globs the sim namespace, so the
compiler makes every module name a sibling as `super::sibling` and anything
else as `crate::sim::NAME`; leaves never glob.

The limit: the scan sees named paths only. Most coupling between folders goes
through `Simulation` methods and fields (`self.ai.*`, `ai_goto_unit`,
`boards_ship_here`, ...), which a path scan cannot attribute to a folder, so a
passing test does not mean a folder uses nothing above it. The call-level
boundary is `agents/boundary_tests.rs` (AI world writes) and the step 5 work in
`docs/SIM_SPLIT_PLAN.md`.
