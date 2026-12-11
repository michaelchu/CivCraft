# Ruleset configuration boundary

The native ruleset preserves campaign gameplay and saved identities while
separating editable gameplay from internal compatibility data. Runtime and
build-time BIQ metadata dependencies have been removed. The engine ruleset and
native catalogs are embedded at build time. Editing either layer requires
rebuilding the application. Live reload and a mod loader
are outside this migration.

## Ownership

| Owner | Contents |
| --- | --- |
| `data/rulesets/civcraft/content/` | Player-tuneable unit, building, technology, civilization, experience, and religion catalogs |
| `crates/civcraft-rules/src/rules/engine_rules/` | Internal generic effects, action enablers, extras and roads, disasters, and campaign settings, all as Rust tables |
| Rust simulation modules | Formulas, rule interpretation, state execution, validation, and turn processing |
| `data/presentation/` | Animation pacing, independent of gameplay rules |
| Campaign saves | Current health, activities, discovered technologies, research progress, owned buildings, and other mutable state |

Changing a supported value or composing an existing capability belongs in data.
Adding a new kind of mechanic, effect, action, or state requires engine support.
The migration does not introduce another gameplay scripting language.

## Units

`content/units.toml` retains costs, population costs, combat and bombardment
statistics, movement, capacity, range, support and worker values, and
availability. `domain` is `Land`, `Sea`, or `Air`.

Only non-default values are written. Omitted fields mean `0`, `0.0`, `""` or
`[]`, except `require_support`, which defaults to `1`. `cost_shields`, `attack`,
`defense`, `moves`, `category` and `domain` are always listed.

Civilization availability is not a stored roster. A unit with `unique_civilization`
(for example Samurai for the Japanese) can be built only by that civilization,
and it replaces the unit named by `replaces` for that civilization. Any other
unit is available to every civilization except those whose unique unit replaces
it. `wonder_created` units, Leaders and Armies are never buildable. The optional
`restricted_to` list of civilization nouns limits a non-unique unit to those
civilizations (currently only Scout), and `excluded_from` lists civilizations
that cannot build it although no unique unit of theirs replaces it (Spearman,
Pikeman and Medieval Infantry, from the original Civ III availability data).
Neither can be combined with `unique_civilization`. The frozen fixture
`tests/fixtures/unit_availability_v1.json` records exactly which units each
civilization can build, and a test requires the catalog to reproduce it.

`required_technology` references a compiled technology ID, such as
`TECH_Bronze_Working`; `upgrade_to` and `replaces` reference unit IDs, such as
`swordsman`. Empty strings mean no reference. Resource requirements retain their
named resource vocabulary.

`capabilities` names supported behaviors, including `Fortify`, `FoundCity`,
`Worker`, `JoinCity`, `Paradrop`, `Embark`, `Disembark`, `Airlift`, `AttackAir`,
`IgnoreTerrain`, `Radar`, and transport/combat restrictions. The complete accepted
vocabulary is in `crates/civcraft-rules/src/rules/unit_capabilities.rs`. `ai_roles` names existing
strategies such as `Offense`, `Defense`, `Terraform`, or `NavalTransport`.
Unknown capabilities and roles fail validation. No raw PRTO masks or imported AI
profiles are decoded. Frozen native capability and strategy expectations live in
the test fixtures.

`enslave_result` retains a native unit ID for the unfinished enslave mechanic;
its presence does not promise execution support. Unused import bytes and indices
have been removed. `UnitKind` is a data-driven index handle backed by
`content/units.toml`.

## Engine-owned bindings

Values that tie a record to artwork, to saved-game identity or to presentation
are not tuning knobs and are not in the TOML files. They live in
`crates/civcraft-rules/src/rules/native/bindings.rs`: unit art folders and installation labels,
which units play bombardment impact effects, each technology's persistent
`Tech` save index, and each civilization's palette colors, city style and
culture group. Unit art defaults to the unit's display name under the `base`
installation, so only exceptions are listed. The loaders reject TOML that
still contains these keys, and reject a technology or civilization with no
binding. Technology save indices must never change or be reused. Unit
icon indices, Civilopedia keys, technology-tree coordinates and the unused
crater flag have been removed; nothing read them.

## Buildings

`content/buildings.toml` defines the active runtime improvements and wonders.
Each has a stable `id`, display name, genus, cost, upkeep, requirements,
obsolescence, and flags. The original source records and import mappings have been
removed.

`requirements`, `obsolete`, `flags` and `culture_per_turn` are omitted when empty
or zero. `cost` and `upkeep` are always listed.

Named requirement targets replace numeric references:

```toml
requirements = [{ kind = "Tech", present = true, target = "TECH_Flight" }]
obsolete = [{ kind = "Tech", present = true, target = "TECH_Motorized_Transportation" }]
```

`Improvement` and `OwnerBuildingCount` targets use building IDs. `Resource`
targets use strategic resource names. `OwnerBuildingCount` uses `count` for its
threshold; scalar requirements such as `MinSize` retain `value`.

Technology targets and every `Tech` requirement in the engine rule tables name
Civ III advances only (by catalog ID or display name). There are no Freeciv
compatibility identities; an unknown name is a load error. Retired tech indices
stay reserved so saved games keep their meaning.

Building IDs, counts, and obsolescence policy (`selected_obsolescence`) resolve
directly from `content/buildings.toml` via data-driven `Building` handles.

## Technologies and civilizations

Technologies omit empty `prerequisites` and `flags`, and `required_for_era`
unless it is `false`. Civilizations list only the traits they have
(`militaristic = true`); an omitted trait is `false`.

## Terrain and governments

Base terrain yields, road/railroad bonuses, and movement costs live in
`crates/civcraft-rules/src/rules/terrain_catalog.rs`, paired with `crates/civcraft-rules/src/rules/engine_rules/extras.rs` for Freeciv
extras and roads. Civ III terrain/resource
identities and artwork mappings stay in their existing Rust adapters, and city
economy and resource yield overrides live directly in `crates/civcraft-rules/src/rules/native/`.

Government definitions, prerequisites, and unit-support rules live directly in Rust
(`crates/civcraft-rules/src/rules/native/` and `crates/civcraft-sim/src/sim/politics/government.rs`), while `crates/civcraft-rules/src/rules/engine_rules/effect_table.rs`
supplies the rate cap, empire size, and civil-war chance for every campaign
government. Every government's rate cap is 100%, as in Civ III, where only what
the player can afford limits science and entertainment funding.

Some government economics do not come from `effect_table.rs` at all:

- Corruption and waste: the formula is `conquests_waste_fraction` and its
  optimal-city ladder in `crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`.
  It reads each government's BIQ GOVT corruption class from
  `crates/civcraft-rules/src/rules/native/governments.rs`; its provisional
  parameters live in `crates/civcraft-rules/src/rules/native/waste.rs`.
- Pollution: `city_pollution` and `pollution_risk` in
  `crates/civcraft-sim/src/sim/environment/pollution.rs`, reading the BIQ
  `pollution` value of each building in `buildings.toml`.
- Hurry methods and draft limits: the BIQ GOVT `hurrying` and `draftLimit`
  fields on each government in `crates/civcraft-rules/src/rules/native/governments.rs`,
  applied by `rush_cost`/`pop_rush_cost` in
  `crates/civcraft-sim/src/sim/urban/buildings.rs` and `draft_limit` in
  `crates/civcraft-sim/src/sim/military/draft.rs`.

`effect_table.rs` no longer carries `OutputWaste*` or `Pollu*` rows; waste
and pollution come from the code named above. The owner's decisions on the numbers that
`conquests.biq` and the Civilopedia leave open (the corruption formula, the
Civ III pollution model, gold rush at zero shields) are recorded in
[`AGENTS.md`](../AGENTS.md) under "Recorded exceptions: Conquests mechanics
without a definite number (2026-12-10)".

Diplomacy policy parameters live directly in `default_diplomacy()` in
`crates/civcraft-rules/src/rules/policies.rs`: the AI negotiation valuations
(`NegotiationPolicy`, including the trust a demand costs) and the treaty-clause
valuations (`ClausePolicy`: embargo, passage, alliance, protection, contact and
worker prices). The clause logic that reads them (valuation, validation and
execution) stays in `crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs`,
and the deal term `DEAL_TURNS` in `deals.rs`, as the AGENTS.md exception
"Civ III treaty clauses and espionage unlock" records.

## Supported states

Unit activity execution remains in Rust. Whether a unit can fortify, found a
city, or perform another supported action comes from its capabilities and engine
action requirements. State modifiers use the existing effect graph: for example,
`Fortify_Defense_Bonus` and healing effects can require `Activity = Fortified`.
Building prerequisites and obsolescence are editable in the building catalog;
building-dependent effects remain in the engine effect graph.

This migration preserves these supported states. It does not add an arbitrary
state-transition editor or new building disabled/damaged states. Individual
entities' current states continue to live in campaign saves.

## Policy and settlement rules

AI strategy, diplomacy, vassalage, settlement AI, Great Leader odds, village
outcomes, and barbarian/partisan unit selections live directly in Rust
(`crates/civcraft-rules/src/rules/policies.rs` and `crates/civcraft-rules/src/rules/native/`). Supported village reward
kinds (`Gold`, `Technology`, `Reinforcements`, `Barbarians`, `Settlement`,
`Map`) and their weights are validated alongside the unit catalog at
initialization.

## Compatibility and evidence

Native catalogs load directly from `data/rulesets/civcraft/content/*.toml`
via `crates/civcraft-rules/src/rules/native/` and `crates/civcraft-rules/src/rules/policies.rs`. Neither path joins
source records or requires BIQ files, hashes, source indices, or raw flag
encodings. Building obsolescence policy (`selected_obsolescence`) lives directly
in `content/buildings.toml`. Existing unit and technology save identities remain
unchanged.

Civilizations use stable IDs for saved identity, starting profiles and unit
availability. Display names do not control gameplay. Unit catalog race labels
match each civilization’s canonical Civ III `noun`; prototype faction aliases
are no longer supported. Frozen native technology, building, unit
capability, and obsolescence fixtures check behavior independently of import
metadata. Save tests and headless scenarios exercise the resulting simulation.
Do not update baselines merely to make a migration pass.

Civ III art files remain a separate runtime asset dependency. This change does
not replace or remove those assets.

## Religion

The owner-authorized religion extension uses
`data/rulesets/civcraft/content/religion.toml`. Like the existing custom diplomacy
policy fragments, these values are embedded at build time; rebuild after editing.
It controls influence bounds/decay, city thresholds, local and trade pressure,
policy benefits, diplomatic modifiers and change cooldowns. The typed loader
rejects unknown fields and invalid ranges. Each fixed faith entry specifies its stable ID, name, technology prerequisite
and bonus. Government does not restrict policy choices. Faiths are founded through
standard catalog technologies; religion adds none of its own.
