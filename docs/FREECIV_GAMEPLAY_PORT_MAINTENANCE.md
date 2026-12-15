# Freeciv gameplay port maintenance

This guide is the maintainer workflow for the single-player Freeciv gameplay
port. It explains where to change the CivCraft ruleset, how to preserve Civ III
campaign content, how to update the pinned Freeciv source, and how to extend
parity fixtures. The [port plan](FREECIV_GAMEPLAY_PORT_PLAN.md) remains the
scope, status, and subsystem-difference ledger.

## Authority and boundaries

- Freeciv engine behavior and the initial gameplay baseline come only from the
  pinned revision and its `civ2civ3` ruleset. The current pin is
  `9ff184b6eb128ca636c7ad6269e27aa959600006`.
- Engine mechanics data belongs in the Rust tables under
  `crates/civcraft-rules/src/rules/engine_rules/`. `classic` and other rulesets must not be
  used to fill gaps. The sibling `default/` and `nation/` files are dependencies
  in the selected ruleset's include closure, not alternate gameplay baselines.
- Civ III: Conquests source records provide retained campaign identities,
  values, and provenance only. Freeciv source and the selected C2C3 ruleset are
  authoritative for gameplay mechanics and behavior.
- Gameplay state and transitions stay in `crates/civcraft-sim/src/sim/`; rules and catalogs stay in
  `crates/civcraft-rules/src/rules/` and `data/rulesets/`; rendering and asset lookup stay behind the
  client/view boundary. Keep shared requirement/effect/action evaluation as
  the single path for calculations.

## Change the CivCraft ruleset

1. Edit the corresponding table under `crates/civcraft-rules/src/rules/engine_rules/`.
   `action_enablers.rs` owns actions and enablers, `effect_table.rs` owns
   effects and their requirements, `extras.rs` owns extras and roads, and
   `campaign.rs` owns the game settings. Record the reason and intended Freeciv
   behavior in the change description.
2. Keep inherited engine defaults that affect gameplay explicit in
   `campaign.rs` when the campaign relies on them. Do not silently fall back
   to values from another Freeciv ruleset.
3. If a rule name, requirement, effect, action, or content universal changes,
   update the owning adapter in `crates/civcraft-rules/src/rules/` or `crates/civcraft-sim/src/sim/` and its focused
   source-backed checks. Avoid adding a second subsystem-specific calculation.
4. Compare the change against the pinned Freeciv `civ2civ3` source in
   `reference/freeciv`. The tables in `crates/civcraft-rules/src/rules/engine_rules/` keep Freeciv's
   rule names, but they are CivCraft's own code and are not checked against
   upstream file hashes.
5. Run the tests in `crates/civcraft-rules/src/rules/engine_rules/` and the affected release
   scenarios. `RulesetData::campaign_default()` validates every requirement
   name in the tables when it is first used.

When advancing Freeciv, use a clean checkout or detached worktree for the new
full commit. Review changes to `data/civ2civ3/`, inherited `data/default/`
hooks, the included nation files, and the relevant `common/` and `server/`
implementations before copying anything. Preserve the current CivCraft
overrides; copy only the selected C2C3 files and required include dependencies.
Update the revision in this guide, the port plan, the baseline README and
manifest, plus any fixture metadata affected by the change. If generated engine
identifiers or ruleset enums change, update their source-derived tables in
`crates/civcraft-rules/src/rules/engine_rules/identifiers.rs` and the adapters that consume them.

For example, from `app/`, check the source revision and review the selected
ruleset diff before importing it:

```sh
git -C ../freeciv rev-parse HEAD
git -C ../freeciv diff <old-revision>..<new-revision> -- \
  data/civ2civ3 data/default/default.lua data/default/nationlist.ruleset
cargo test --offline packaged_baseline_loads_only_selected_civcraft_ruleset_files
```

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

## Extend parity fixtures

Use the comparison ledger in the port plan to select the owning subsystem and
native source function. Each Freeciv fixture must record its own exact source
revision, ruleset, relevant function or setup, and any server/library/compiler
hashes needed to reproduce it. Do not assume every existing fixture uses the
current pin: `freeciv_mapgen_vectors.tsv` intentionally records the earlier
3.3.90.14-dev `eb8c703` oracle, while several later fixtures record
`9ff184b6eb128ca636c7ad6269e27aa959600006`.

Oracle generators are no longer distributed in this repository. The combat
and border fixtures use the `9ff184b6` source pin. The checked-in native mapgen
vector predates that pin and records `eb8c703`. Reconstruct any replacement
independently from the exact recorded source, server, data, and setup; never
pair a server binary with data from a different revision or alter an oracle to
match CivCraft. Add the
new vector to the owning subsystem's test module and label source-native results
separately from CivCraft adaptations. For a mechanics change, run its focused
check and then `cargo test --offline --all-targets -- --test-threads=4` plus
`cargo build --offline --release`; keep desktop/UI review separate.

Keep `tests/fixtures/freeciv_mapgen_vectors.tsv` separate from
`tests/fixtures/civcraft_mapgen_vectors.tsv`: the former is historical native
Freeciv output, while the latter is a CivCraft self-regression baseline with
Civ III resource placement and start scoring. For intentional topology,
content, or RNG differences, retain the Freeciv vector and record the adaptation
beside the CivCraft result rather than overwriting either expectation.
Regenerate the CivCraft self-regression vector with
`cargo test --offline dump_civcraft_mapgen_vectors -- --ignored --nocapture`.

At minimum, preserve fixture provenance and report failures by case and detail.

## Recorded differences and compatibility

The subsystem comparison ledger in `FREECIV_GAMEPLAY_PORT_PLAN.md` is the
source of truth for intentional differences and deferred work. In particular,
it records the Civ III unit/building/technology catalog, Civ III terrain and
resource adaptation, X-wrap and bounded-Y map topology, omitted Freeciv-only
Storm units, road/Harbor-based trade-route creation, and CivCraft's own
espionage model. Update the owning ledger row when one of these decisions changes.

The gameplay simulation remains authoritative behind CivCraft's existing
command/client-view boundary; rendering consumes simulation state. The save header is
set in `crates/civcraft-sim/src/sim/io/save.rs` and the wire layout in `crates/civcraft-sim/src/sim/io/save/schema.rs`. Old
saves need not stay loadable. World rendering, city tile labels, route planning
and AI targeting share the saved observations.

P14 is complete when a maintainer can identify the authority and owner for a
ruleset change, content mapping, upstream revision, and parity vector; every
unresolved mapping remains explicit; and the port plan records the current
compatibility outcome and intentional differences.
