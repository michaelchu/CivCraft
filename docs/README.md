# CivCraft documentation

Start here for the project’s current sources of truth:

- [Architecture](ARCHITECTURE.md) — executable entry points, crate dependencies, ownership and boundary tests.
- [Desktop profiling](DESKTOP_PROFILING.md) — diagnosing frame, turn and autosave latency.
- [`FREECIV_GAMEPLAY_PORT_PLAN.md`](FREECIV_GAMEPLAY_PORT_PLAN.md) — gameplay authority, recorded exceptions, and the subsystem comparison ledger.
- [Freeciv AI algorithm audit](FREECIV_AI_ALGORITHM_AUDIT.md) — measured late-game costs, source comparisons, and open efficiency gaps.
- [`FREECIV_GAMEPLAY_PORT_MAINTENANCE.md`](FREECIV_GAMEPLAY_PORT_MAINTENANCE.md) — maintaining the port and its provenance.
- [`HEADLESS_ANALYTICS.md`](HEADLESS_ANALYTICS.md) — headless scenarios, tracing, and analytics.
- [`SONATA_PROFILES.md`](SONATA_PROFILES.md) — per-seat AI tuning and matched games.
- [`SONATA_TUNING_RESULTS.md`](SONATA_TUNING_RESULTS.md) — profile comparisons, complete games and replay checks.
- [Report verification and cleanup](REPORT_STORAGE.md) — checking published evidence and managing old runs.
- [`SIMULATION_STATE.md`](SIMULATION_STATE.md) — durable state, query cache ownership, and invalidation.
- [`SCENARIOS.md`](SCENARIOS.md) — scenario ownership, lifecycle, fixtures, and test boundaries.
- [`CIV3_ASSET_RETRIEVAL_RECONCILIATION.md`](CIV3_ASSET_RETRIEVAL_RECONCILIATION.md) — restored media resolver plan and implementation status.
- [`UI_REVIEW.md`](UI_REVIEW.md) — current renderer contract and visual review.
- [`CIV3_UI_SCREENS.md`](CIV3_UI_SCREENS.md) — art and reference for each panel; its file sizes are in [`CIV3_UI_ART_INDEX.md`](CIV3_UI_ART_INDEX.md).
- [`CIV3_UI_OPEN_ITEMS.md`](CIV3_UI_OPEN_ITEMS.md) — what the ported screens still lack or do differently.
- [`DEALS.md`](DEALS.md) — gold, resource and treaty deals that keep running.
- [`VASSAL_STATES.md`](VASSAL_STATES.md) — vassal agreements and their rules.
- [`FREECIV_FRACTAL_TERRAIN_PORT_AUDIT.md`](FREECIV_FRACTAL_TERRAIN_PORT_AUDIT.md) — historical comparison of the retired Fractal generator with Freeciv.
- [`CIV3_SPRITE_USAGE_GAPS.md`](CIV3_SPRITE_USAGE_GAPS.md) — unused and missing Civ III art, as a work list.
- [`CIV3_UNIT_ROSTER.md`](CIV3_UNIT_ROSTER.md) — campaign units, unique units and their source art.
- [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md) — how to read Civ III's rules and drawing code from its program.
- [`RULESET_CONFIGURATION.md`](RULESET_CONFIGURATION.md) — editable gameplay, compiled technology tree, and retained metadata boundaries.
- [`reference/freeciv`](../reference/freeciv) — pinned Freeciv source and ruleset authority.

Focused audits remain beside the source-of-truth document they support.

## Architecture reviews

- [Architecture and type hardening handoff](TYPE_HARDENING_HANDOFF.md) — command boundaries, desktop selection and human notification queues.

- [Core types audit and migration design](CORE_TYPES_MIGRATION.md) — typed routes, rates, campaign time, identifiers and compatibility checks.
- [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md) — the December 10 review covering findings by lens, the Conquests source research behind the owner decisions in [`AGENTS.md`](../AGENTS.md), and the remediation wave plan.
- [`ARCHITECTURE_EVALUATION.md`](ARCHITECTURE_EVALUATION.md) — the Round 2 evaluation (2026-12-09) and its batch-by-batch status record. Read its statuses with the 2026-12-10 corrections it now carries.

## Completed plans (decision records)

These plans are finished. They are kept because they record what was decided and why,
not as work still to do.

- [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md) — splitting `sim` into subsystem folders and the AI boundary; records why no crate was split off `civcraft-sim`.
- [`CLIENT_GAME_PLAN.md`](CLIENT_GAME_PLAN.md) — decomposing the desktop client's `Game` struct.
- [`superpowers/specs/2026-11-17-great-leader-design.md`](superpowers/specs/2026-11-17-great-leader-design.md), [`superpowers/specs/2026-11-19-culture-core-design.md`](superpowers/specs/2026-11-19-culture-core-design.md) and [`superpowers/specs/2026-12-08-era-splash-design.md`](superpowers/specs/2026-12-08-era-splash-design.md) — implemented feature designs.
- [`superpowers/plans/2026-12-08-era-splash.md`](superpowers/plans/2026-12-08-era-splash.md) — implementation plan for the era splash, now shipped (`src/client/screens/era_splash.rs`).
- [`AI_BRAINS_PLAN.md`](AI_BRAINS_PLAN.md) and the [AI interface design](superpowers/specs/2026-12-12-ai-interface-design.md) with its [plan](superpowers/plans/2026-12-12-ai-interface.md) — swappable computer players: the classic AI behind an internal brain table, and new agents on a public, player-shaped interface. The design wins where it differs from the older plan; [`AGENTS.md`](../AGENTS.md#computer-players) has the working rules.

## Developer setup

Run the commands below from the repository root.

Clone with the Freeciv reference submodule, or run `git submodule update --init` after a normal clone. Find the reference source in `reference/freeciv`.

If you want to contribute or read how CivCraft works, start with the [architecture guide](ARCHITECTURE.md). The [documentation index](#civcraft-documentation) covers the headless AI simulations ([HEADLESS_ANALYTICS.md](HEADLESS_ANALYTICS.md)), the test scenarios ([SCENARIOS.md](SCENARIOS.md)), and asset loading ([CIV3_ASSET_RETRIEVAL_RECONCILIATION.md](CIV3_ASSET_RETRIEVAL_RECONCILIATION.md)).

Set up the Git hooks and run formatting, Clippy and tests.

```sh
./scripts/install-git-hooks.sh
./scripts/check-rust.sh
```

Run the three-turn smoke test with `CIVCRAFT_SOURCE_DIR` set to an installation containing `Conquests/Art/Terrain`. Without that directory, the test is skipped.

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" ./scripts/smoke-test.sh
```

Set `CIVCRAFT_SMOKE_TURNS` to change the turn count.

On macOS, check the idle main menu and campaign for memory leaks. Allow about 75 seconds after the build. The same asset requirements apply.

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" ./scripts/check-desktop-memory.sh
```

To capture the UI scenes used in the project README, run the review gallery. Use a complete *Civilization III* install and a build with the `ui-review` feature, disabled by default.

```sh
cargo build --release --features desktop-audio,ui-review
./target/release/civcraft --ui-review /tmp/civcraft-shots --tileset civcraft --window-size 1920x1080
```

For advisor screens, use `--window-size 1376x774` so the fixed-size panels fill more of the frame. The opening and closing campaign images come from saves captured with `--load PATH --tileset civcraft --screenshot world.png`.

See [docs/UI_REVIEW.md](UI_REVIEW.md) for details.

## Reconstructing Civilization III

A unit’s production cost is easy to find in `conquests.biq`. Reconstructing the rules for defender selection or territory scoring takes more than a table of values.

The [C3X project](https://github.com/maxpetul/C3X) was a key reference for reverse engineering *Conquests*. Function names and data structure notes helped locate the relevant code in the original executable. The C3X changelog helped distinguish original behavior from fixes and additions introduced by the mod.

The [research process](CIV3_EXE_RESEARCH.md) includes cross-checks against the Civilopedia, `conquests.biq` and the original executable. Findings based solely on the executable require two independent readings that agree. See the [rules audit](CIV3_RULES_AUDIT.md) for confirmed behavior and open questions.

No C3X or Freeciv installation is required. For details on pathfinding and citizen assignment, see [algorithms derived from Freeciv](RETAINED_FREECIV_DEPENDENCIES.md).
