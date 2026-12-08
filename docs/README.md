# CivCraft documentation

Start here for the project’s current sources of truth:

- [`FREECIV_GAMEPLAY_PORT_PLAN.md`](FREECIV_GAMEPLAY_PORT_PLAN.md) — gameplay scope, status, and validation ledger.
- [Freeciv AI algorithm audit](FREECIV_AI_ALGORITHM_AUDIT.md) — measured late-game costs, source comparisons, and open efficiency gaps.
- [`FREECIV_GAMEPLAY_PORT_MAINTENANCE.md`](FREECIV_GAMEPLAY_PORT_MAINTENANCE.md) — maintaining the port and its provenance.
- [`HEADLESS_ANALYTICS.md`](HEADLESS_ANALYTICS.md) — headless scenarios, tracing, and analytics.
- [`SIMULATION_STATE.md`](SIMULATION_STATE.md) — durable state, query cache ownership, and invalidation.
- [`SCENARIOS.md`](SCENARIOS.md) — scenario ownership, lifecycle, fixtures, and test boundaries.
- [`RELIGION_IMPLEMENTATION_PLAN.md`](RELIGION_IMPLEMENTATION_PLAN.md) — religion rules, integration steps, and validation criteria.
- [`CIV3_ASSET_RETRIEVAL_RECONCILIATION.md`](CIV3_ASSET_RETRIEVAL_RECONCILIATION.md) — restored media resolver plan and implementation status.
- [`UI_REVIEW.md`](UI_REVIEW.md) — current renderer contract and visual review.
- [`CIV3_UI_SCREENS.md`](CIV3_UI_SCREENS.md) — art and reference for each panel; its file sizes are in [`CIV3_UI_ART_INDEX.md`](CIV3_UI_ART_INDEX.md).
- [`CIV3_UI_OPEN_ITEMS.md`](CIV3_UI_OPEN_ITEMS.md) — what the ported screens still lack or do differently.
- [`DEALS.md`](DEALS.md) — gold, resource and treaty deals that keep running.
- [`VASSAL_STATES.md`](VASSAL_STATES.md) — vassal agreements and their rules.
- [`FREECIV_FRACTAL_TERRAIN_PORT_AUDIT.md`](FREECIV_FRACTAL_TERRAIN_PORT_AUDIT.md) — how the fractal map generator differs from Freeciv's.
- [`CIV3_CONQUESTS_UNIT_ART_COVERAGE_AUDIT.md`](CIV3_CONQUESTS_UNIT_ART_COVERAGE_AUDIT.md) — source art for each campaign unit.
- [`CIV3_SPRITE_USAGE_GAPS.md`](CIV3_SPRITE_USAGE_GAPS.md) — unused and missing Civ III art, as a work list.
- [`CIV3_UNIT_ROSTER_RECONCILIATION.md`](CIV3_UNIT_ROSTER_RECONCILIATION.md) — active campaign unit catalog and source mappings.
- [`reference/freeciv`](../reference/freeciv) — pinned Freeciv source and ruleset authority.

Focused audits remain beside the source-of-truth document they support; obsolete
historical and migration-only notes have been removed.

- [`RULESET_CONFIGURATION.md`](RULESET_CONFIGURATION.md) — editable gameplay, compiled technology tree, and retained metadata boundaries.
