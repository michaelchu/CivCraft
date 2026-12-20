# Core types audit and migration design

**Audit baseline** — [main at 12b16d3b](https://github.com/michaelchu/CivCraft/tree/12b16d3be2aafccc186579bfa2c9576e69dc9240). The implementation builds on `c1d6719e`. Counts below refer to the original audit.

## Implemented boundaries

| Area | Changes | Compatibility |
|---|---|---|
| Single steps | [Movement](../crates/civcraft-sim/src/sim/mobility/movement.rs) and refusal feedback share a checked `EightWayDirection`, clockwise from north. Offset commands use `MapOffset` and capture a missing neighbor as `InvalidMoveOffset` at creation. | Desktop, Sonata, scenarios and route execution still supply numeric indices. `MoveByDirection` checks the index after ownership validation. Invalid directions remain silent and valid blocked steps retain their script feedback. External exhaustive matches must handle the new rejection variant. |
| Routes | The [seat map view](../crates/civcraft-sim/src/sim/agent_api/view/map.rs) accepts a native `TilePos` and a `Departure`, returning `Option<TurnDuration>`. [Sonata relief](../crates/civcraft-agents/src/sonata/relief.rs) uses it for assignment and dispatch. Topology distinguishes `MapOffset` from positions. Route search distinguishes movement fragments from whole points. | Existing travel methods delegate to the typed path. |
| Route budgets | Single and multi-goal searches carry `MoveFragments`. The guard search supplies a finite inclusive budget. Unbounded searches use `None`. Goto previews spend fragments and landing selection ranks by additional turns after departure. | Unit records and preview points retain their integer fields. Border scoring converts fragments to thirds of a move. |
| Bombardment | Desktop, Sonata, scenarios and fixtures construct `Command::Bombard(id, TilePos::new(x, y))` from native tile coordinates. | This changes the Rust variant arity. Dispatch passes the original coordinates to `try_ranged_bombard` so `can_bombard_tile` still rejects out-of-bounds positions before visibility checks. Repeated and precision orders retain their coordinate pairs. |
| Campaign time | The [calendar](../crates/civcraft-sim/src/sim/state/calendar.rs) and victory scoring use the same `Turn` as the seat view. Sonata adds a `TurnDuration` with saturation and keeps plans through their expiry turn. | Seat API exports and the negative-counter fallback to zero remain unchanged. Sonata stores a u32. Campaign saves keep signed counters and signed calendar years. |
| Economy | [EconomicRates](../crates/civcraft-sim/src/sim/finance/economy/rates.rs) validates the split. `TradeAllocation` names the rounded outputs. Classic funding, Sonata, desktop commands and forecasts use the shared checks. | Saved rates and raw commands keep their array order. Government permissions remain contextual. |
| United Nations voting | Human and agent replies must name a candidate in the live roster. A checked ballot carries either a `PlayerSlot` or an explicit abstention. | Commands, brain answers and saved election records keep `Option<usize>`. An invalid human vote leaves the ballot open. Invalid agent replies retain the abstention fallback. |
| Player and deal identity | Commands validate the actor against the roster. Seat control and cancellation use `PlayerSlot`. Diplomacy, news and desktop views use `DealId`. | Deal IDs serialize as u32. Rust callers reading the typed fields use `Command::cancel_deal(id)` or `id.get()` at a raw boundary. |
| City selection | Desktop and UI review use `has_selected_city()` to check whether the selected ID still exists. | Missing and stale IDs both return false. No caller needs a city index. |
| Captured cities | Desktop, seat brains and settlement use `CaptureResponse::Keep` or `Raze`. The shared popup still accepts conversion on its first row and refuses on its second. | `Command::answer_capture` preserves the public `AnswerCapture(bool)` representation. Both command dispatch and off-turn agent answers decode true as raze and false as keep. |
| Command outcomes | The desktop façade exports `CommandOutcome` and `CommandRefusal`. A rejected order carries the owned city’s `HurryRefusal`, an invalid direction for an owned unit, or `Unspecified` when no public reason is available. | The new `refusal` field is absent on success. Boolean entry points use the same dispatch, preserving notification order, cache invalidation and any effects before refusal. Missing and foreign entities are indistinguishable. |
| Sonata memory | Plans and campaign notes require a nonzero `PlanId`. Assignments and voyages can have no plan. Decoding rejects duplicate open IDs and zero in required fields. | Optional links retain the zero sentinel on disk. The memory version and quotas stay unchanged. |

**Validation** — Passed 12 topology tests, two topology doctests, 185 simulator tests, 113 agent tests and one agent boundary check. Formatting and workspace and headless Clippy checks passed. The pre-change Sonata memory sample matched byte for byte. Tests also compared deal ID encoding with raw u32 values, cancelled the same deal before and after reload, exercised allocator wraparound and checked all 66 valid rate splits. No long simulations were run.

**Scope** — This migration covers the boundaries above. Unrelated coordinate pairs, owner indices and dates remain in their existing representations. Keep stockpiles, signed yields, probabilities and policy weights separate when a specific conversion warrants another type.

The precedent is [UnitId and CityId](../crates/civcraft-sim/src/sim/state/entity_ids.rs). Their explicit constructors and accessors make integer conversions searchable. Continue [AD-5](ARCHITECTURE_REVIEW_2026-12-10.md#ad-5) from the current implementation. Unit and city IDs are already typed. The remaining hazards include coordinate systems, units of measure, player slots and validated combinations of values.

## Evidence and scope

The table counts distinct tracked Rust files containing each pattern at the pinned revision. Counts include tests, comments and partial identifier matches such as `founded_turn`. A pair of integers can also mean a range or two yields. Use these figures to estimate review scope. They do not measure defects or prescribe a conversion quota.

| Search pattern | Files | What to examine |
|---|---:|---|
| `\(i32, i32\)` | 178 | Native tiles, transformed positions, offsets, unrelated pairs |
| `owner: usize` | 176 | Player identity crossing a collection index boundary |
| `turn: (i32\|u32)` | 65 | Date, duration, deadline and missing-value conventions |
| `rates: \[i32; 3\]` | 18 | Tax shares versus allocated trade output |
| `moves_left: i32` | 10 | Remaining fragments versus full movement points |
| `plan: u16` | 6 | Sonata plan references and the zero sentinel |

Reproduce from the repository root with the following read-only command.

```sh
for pattern in '\(i32, i32\)' 'owner: usize' 'turn: (i32|u32)' 'rates: \[i32; 3\]' 'moves_left: i32' 'plan: u16'
do
    git grep -lE "$pattern" 12b16d3b -- 'src/*.rs' 'crates/*.rs' | wc -l
done
```

### Where the types belong

Keep the [existing dependency graph](ARCHITECTURE.md). Each type belongs with the code that defines its meaning. Expose only the types needed by each simulation facade.

| Owner | Proposed responsibility | Consumers and constraints |
|---|---|---|
| `civcraft-rules` world topology | Native tile positions, map-space offsets and coordinate transforms | Map generation and simulation use the same geometry. Keep dimensions and wrapping on the map object. |
| `civcraft-sim` | Route costs, movement allowance, campaign time, player slots, deal identity and economy validation | Expose selected values through `agent_api`, `scenario` and client interfaces. Keep live state private. |
| `civcraft-agents` | Sonata plan identity, phase-specific policy, conversions at the memory boundary | Import simulation concepts through `agent_api` only. Classic AI lives inside the simulator. |
| Root desktop, scenarios and headless | Convert UI input, fixtures and reports at their existing boundaries | Preserve slider order, CLI seat numbering, JSON keys and trace units. |
| Profile schema and tools | Profiling records and offline utilities | No gameplay dependency or migration proposed. |

## Migration sequence

### 1. Map positions and offsets

[MapWrap](../crates/civcraft-rules/src/world/topology.rs) accepts four integers in `offset`. The first pair is native, the second a displacement in transformed map coordinates. It converts, adds, converts back and normalizes. `eight_way_offset` instead recognizes one of eight direction vectors. [Sonata Grid](../crates/civcraft-agents/src/sonata/geometry.rs) also exposes wrapped distance alongside an unwrapped helper.

* Introduce `TilePos` for a native coordinate pair and `MapOffset` for a displacement. Keep transformed `MapPos` internal to topology until another layer needs it. Represent a single allowed direction separately when migrating neighbor lookup.
* A position identifies the coordinate system. It cannot guarantee bounds on every map. Make the receiving map normalize horizontal coordinates, reject out-of-range rows and check indices before indexing. Preserve existing behavior for flat test grids.
* Add named operations such as `offset_tile(origin, delta)` and `step_distance_between(a, b)`. Avoid arbitrary addition of positions and a topology-free distance method. Keep culture distance and route cost distinct from geometric steps.
* Start with [the seat map view](../crates/civcraft-sim/src/sim/agent_api/view/map.rs) and [Sonata relief](../crates/civcraft-agents/src/sonata/relief.rs). Expose the coordinate value through the seat facade. Keep any helper that reads terrain, visibility or ownership behind that facade.

**Exit check.** Compare old and typed results at both row parities, both poles, a seam and an interior translation. Check an unwrapped control. Compile a negative example passing a displacement as a destination. Leave serialized entity `x` and `y` fields unchanged in this slice.

### 2. Movement and time

[Route search](../crates/civcraft-sim/src/sim/mobility/movement/routes.rs) calculates remaining fragments at each node. [Movement rules](../crates/civcraft-sim/src/sim/unit/movement_rules.rs) supply the conversion factor. Sonata uses both whole movement points for rough ranking and remaining fragments for availability. A bare integer conceals the difference.

Use `MovePoints` for whole-point stats and `MoveFragments` for budgets and costs. Centralize conversion through the campaign rules. Keep unreachable routes as `None`. Handle unlimited search bounds separately from arithmetic on finite costs. Avoid blanket integer conversions and cross-unit arithmetic.

Use `TurnDuration` for elapsed turns. Reserve `Turn` for an absolute campaign date. The [seat view](../crates/civcraft-sim/src/sim/agent_api/view.rs) currently converts signed simulation time to unsigned with a fallback of zero. Inventory negative sentinels before changing that boundary. Document inclusive expiry in Sonata and test the exact expiry turn plus its successor.

The additive seat API has this signature. See [Writing a computer player](WRITING_AN_AGENT.md) for usage.

```rust
enum Departure { CurrentTurn, NextTurn }

fn travel_time(
    &self,
    unit: UnitId,
    destination: TilePos,
    departure: Departure,
) -> Option<TurnDuration>
```

Both legacy methods delegate to this implementation. A unit already there takes zero turns. An exhausted own unit one ordinary step away takes two turns counted from now, or one from the next turn. Visible rival estimates use a full allowance. Preserve the visibility check before resetting moves.

**Exit check.** Exercise partial movement, a later-turn river crossing with and without Engineering, blocked routes and two worlds with identical remembered roads. A typed budget still needs the correct node's remaining moves. A typed tile still needs the observer's knowledge. Keep the [movement regressions](../crates/civcraft-sim/src/sim/mobility/movement/tests.rs).

### 3. Economic rates

[Command handling](../crates/civcraft-sim/src/sim/finance/economy.rs) and [seat forecasts](../crates/civcraft-sim/src/sim/agent_api/view/cities.rs) validate similar arrays with different permissions. The previous `set_rates` summed before bounding inputs. The shared validator now checks each component first, so even extreme malformed commands cannot overflow that sum.

The simulator defines `EconomicRates` with private storage and named science, tax and luxury accessors. A checked constructor validates each share in 0–100, ten-point increments and a total of 100. Keep contextual checks at the point of use.

| Operation | Preserve |
|---|---|
| Allocate trade | No government cap. Return a distinct allocation of amounts. Preserve remainder ordering including ties. |
| Set rates | Apply the current cap and revolution lock. Reject invalid input without mutating state. |
| Forecast current budget | The existing split remains readable during revolution. Alternative splits require permission. |
| Forecast another government | Validate against the target government's cap and reject revolution as a target. |
| Classic funding and desktop sliders | Audit `apply_funded_rates` and [slider rebalancing](../src/client/screens/government_view/rates.rs) before changing storage. Verify every producer satisfies the proposed invariant. |

**Exit check.** Exhaust all 66 ten-point splits summing to 100. Include cap boundaries, negative and extreme inputs, off-step values, revolution, trade rounding and no mutation on rejection. Preserve [Sonata's forecast choices](../crates/civcraft-agents/src/sonata/economy.rs).

### 4. Identities and narrower follow-ups

* **PlayerSlot** represents a campaign player index. [Seat predicates](../crates/civcraft-sim/src/sim/state/seats.rs) distinguish actor, viewer, Classic and agent control. These roles can refer to the same slot. Keep role selection explicit. Validate against the current roster at ingress and convert to an index only at collection access. Only [Simulation::player_slot](../crates/civcraft-sim/src/sim/state/entity_ids.rs) constructs slots from live roster entries. Seat control, deal cancellation and voting use that check.
* **DealId** connects [diplomacy](../crates/civcraft-sim/src/sim/politics/diplomacy/deals.rs), `Command::CancelDeal` and the client together. An ID alone cannot authorize cancellation. Test wrong-owner and stale references.
* **PlanId** belongs in [Sonata memory](../crates/civcraft-agents/src/sonata/memory.rs). Use a nonzero 16-bit identifier with `Option<PlanId>` for an unassigned role. Explicitly encode absence as zero in the existing two-byte field. Test allocator wraparound, occupied IDs, dropped plans and the full 64 KiB budget. Keep the separate plan quotas.
* **Gold, shields, food and probabilities** should wait for a specific conversion boundary. Distinguish signed net income from a stockpile and odds from a policy weight. [TerrainControlPercent](../crates/civcraft-rules/src/rules/terrain_catalog.rs) deliberately accepts 101. A universal percentage restricted to 100 would break that contract.

## Compatibility and review gates

1. Record representative outputs before changing each slice. Keep existing raw public methods as adapters during migration. Remove an adapter only after checking callers across features, tests and external interfaces.
2. Keep [campaign persistence](../crates/civcraft-sim/src/sim/io/save.rs) and the Sonata memory codec separate. Transparent serialization can preserve a scalar's representation. It does not enforce a checked constructor on decode. Use checked decoding for constrained values and compare actual bytes. Preserve rejection of corrupt payloads and unsupported headers. If compatibility cannot be demonstrated, stop that storage change and design a versioned migration.
3. Require short, targeted checks for each change. Start with the commands below and add focused tests for the new API. Include a positive example alongside each compile-fail test to catch broken imports. For a storage change, compare pre-change bytes, restored state and one deterministic command after reload.

```sh
cargo test --offline -p civcraft-rules --lib native_distance_matches_neighbor_graph_with_horizontal_wrap
cargo test --offline -p civcraft-sim --lib travel_turns
cargo test --offline -p civcraft-sim --lib river_crossing
cargo test --offline -p civcraft-agents --lib garrison_selection_is_stable_across_the_map_seam
cargo test --offline -p civcraft-sim --lib per_city_remainders_and_rate_checks_match_the_engine
cargo test --offline -p civcraft-sim --lib current_campaign_round_trip_preserves_gameplay_and_topology_state
cargo test --offline --workspace --lib layering_tests
```

These commands exercise selected contracts. The repository's [full baseline procedure](../AGENTS.md#checking-regressions-and-reports) includes 540-turn campaigns. Reserve it for separately authorized gameplay-equivalence work. Focused fixtures establish local contracts only.
