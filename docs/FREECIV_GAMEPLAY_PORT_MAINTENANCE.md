# Freeciv gameplay port maintenance

This historical guide documents the origins of retained rules. For new
gameplay work, follow the [source order](../AGENTS.md) and the
[Conquests audit](CIV3_RULES_AUDIT.md). The [original port plan](FREECIV_GAMEPLAY_PORT_PLAN.md)
records earlier decisions.

## Comparing an inherited rule

See [Freeciv notices](../FREECIV.md) for upstream revisions and licensing.
The original port used `9ff184b6eb128ca636c7ad6269e27aa959600006`.
The later comparison revision was `3efab1385e792dd367e955aee538bafd5ccadd05`.
Use the revision recorded with a fixture when it differs. A local reference
checkout is optional. The game does not read external rulesets.

Campaign actions, effects, extras and calendar settings live in
`crates/civcraft-rules/src/rules/engine_rules/`. Check the owning simulation
code and tests before editing a table. Fixed combat behavior lives in
the simulation. The rules crate supplies bombardment defenses.

## Update Civ III content mappings

The source catalog and the Freeciv-mechanics bridge are separate layers. Keep
source BIQ indices, IDs, and hashes intact; do not infer a mapping from row
order or a similar display name.

| Content | Source data | Runtime bridge and maintenance rule |
|---|---|---|
| Units and unit art | `data/rulesets/civcraft/content/units.toml` has 92 campaign identities, source values, unique replacements, and requirements. Default-valued fields are omitted. Unit art folders and roots are engine-owned bindings in `crates/civcraft-rules/src/rules/native/bindings.rs`. `civilizations.toml` and `experience_levels.toml` hold associated start and rank inputs. | `UnitKind::from_conquests_id` in `crates/civcraft-sim/src/sim/state/model/units.rs` resolves stable identities. When correcting a native record, preserve its stable ID, then check the identity, art path, unique-unit, and start-profile consumers. |
| Unit mechanics profiles | Native unit statistics and capabilities live in `data/rulesets/civcraft/content/units.toml`; the former unit-economics crosswalk has been removed. | `crates/civcraft-sim/src/sim/unit/action_rules.rs` maps native unit capabilities into the shared Freeciv requirement evaluator. For a new or changed unit, update the native record and its focused consumers. Do not copy C2C3 combat, movement, or art values into the Civ III catalog. |
| Buildings | `data/rulesets/civcraft/content/buildings.toml` contains 83 active native rules (an exact clone of the Conquests building records). | Native building rules are authoritative; The same file holds each building's obsolescence, pinned by `tests/fixtures/building_obsolescence_policy_v1.json`. The unused source records have been removed. Never infer save identities from author record order. |
| Technologies | `data/rulesets/civcraft/content/technologies.toml` is the sole source for all 85 researchable native advances, stable runtime indices (bound in `crates/civcraft-rules/src/rules/native/bindings.rs`), display names, prerequisites, eras, and era gates. | `crates/civcraft-rules/src/rules/research.rs` builds the runtime catalog from the native records and `Tech::from_name` resolves catalog IDs and display names. There are no Freeciv technologies: engine rule tables name Civ III advances directly, and retired indices stay reserved for save stability. A Freeciv rule with no Civ III counterpart (Plastics) is dropped. |
| Civilizations | `data/rulesets/civcraft/content/civilizations.toml` preserves 31 playable Conquests identities and their campaign start profiles. | `crates/civcraft-rules/src/rules/civilizations.rs` and `crates/civcraft-sim/src/sim/unit/civilization_start_rules.rs` load them. City style, palette colors, and culture group are engine-owned bindings in `crates/civcraft-rules/src/rules/native/bindings.rs`, not TOML fields. Keep roster IDs and art style bindings explicit. |
| Terrain and resources | `crates/civcraft-rules/src/rules/terrain_catalog.rs` owns terrain yields and climate, and `crates/civcraft-rules/src/rules/engine_rules/extras.rs` owns extras and roads. `economy()` in `crates/civcraft-rules/src/rules/native/economy.rs` owns the campaign resource yield overrides. | Terrain name adaptation is in `crates/civcraft-mapgen/src/mapgen/terrain.rs`; resource identities, habitats, and yields are in `crates/civcraft-rules/src/world/terrain.rs`; Freeciv placement adapted to those resources is in `crates/civcraft-mapgen/src/mapgen/genesis/resources/placement.rs`. Record this as code-owned mapping when changing it; do not claim it is editable through the C2C3 ruleset. |
| Other art | Unit art roots and civilization city styles come from `crates/civcraft-rules/src/rules/native/bindings.rs`. Other terrain, improvement, road, river, and UI sprite selection is resolved by the existing client tileset/theme loaders. | Update the owning mapping in `src/client/resources/tileset/` (the group file that owns the sprite, or `theme.rs` for manifest roles) and its asset/theme coverage checks. Keep presentation mapping out of simulation rules. |

Runtime source-record catalogs and BIQ metadata have been removed. The native
catalogs preserve existing identities and obsolescence behavior. Keep serialized unit, building, and technology IDs stable;
if persistent representation must change, make an explicit save-version and
migration decision.

## Regression fixtures

The active random stream test uses `tests/fixtures/freeciv_random_vectors.tsv`.
Keep the oracle metadata intact. The obsolete combat, research and map
comparison vectors were retired with the external server launcher.

## Recorded differences and compatibility

For active dependencies and migration constraints see the
[retained algorithm inventory](RETAINED_FREECIV_DEPENDENCIES.md).

The gameplay simulation remains authoritative behind CivCraft's existing
command/client-view boundary; rendering consumes simulation state. The save header is
set in `crates/civcraft-sim/src/sim/io/save.rs` and the wire layout in `crates/civcraft-sim/src/sim/io/save/schema.rs`. Old
saves need not stay loadable. World rendering, city tile labels, route planning
and AI targeting share the saved observations.

P14 is complete when a maintainer can identify the authority and owner for a
ruleset change, content mapping, upstream revision, and parity vector; every
unresolved mapping remains explicit; and the port plan records the current
compatibility outcome and intentional differences.
