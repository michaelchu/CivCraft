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
| `data/rulesets/civcraft/content/` | Player-tuneable unit, building, technology, civilization and experience catalogs |
| `crates/civcraft-rules/src/rules/engine_rules/` | Extras and roads, and campaign settings, all as Rust tables |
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

`enslave_result` names the unit created on successful enslavement in
`crates/civcraft-sim/src/sim/military/enslave.rs`. Unused import bytes and indices
have been removed. `UnitKind` is a data-driven index handle backed by
`content/units.toml`.

## Engine-owned bindings

Most artwork and save identity bindings live in
`crates/civcraft-rules/src/rules/native/bindings.rs`: unit art folders and installation labels,
which units play bombardment impact effects, each technology's persistent
`Tech` save index, and each civilization's palette colors, city style and
culture group. Unit art defaults to the unit's display name under the `base`
installation, so only exceptions are listed. The loaders reject TOML that
still contains these keys, and reject a technology or civilization with no
binding. Technology save indices must never change or be reused. The research screen reads `position` and optional `card` from
`technologies.toml` to align the cards with the arrows in the background art.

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

The Conquests TERR records in `crates/civcraft-rules/src/rules/civ3_terrain.rs`
supply terrain yields, movement costs and improvement bonuses.
`terrain_catalog.rs` applies them and defines the custom Glacier tile.
`crates/civcraft-sim/src/sim/unit/movement_rules.rs` prices roads and rails.
Movement and AI escorts use the unit class derived from the
Civ III unit catalog. The conquest state in `military/raze.rs` tracks city
ruins separately from tribal villages. Civ III terrain/resource
identities and artwork mappings stay in their existing Rust adapters, and city
economy and resource yield overrides live directly in `crates/civcraft-rules/src/rules/native/`.

Government definitions and prerequisites live in `crates/civcraft-rules/src/rules/native/governments.rs`.
Every government permits any single budget category to reach 100%. Government
changes preserve the current split. The simulation handles anarchy duration,
including the Religious trait and difficulty limits, in `politics/government.rs`.

Unit support is paid nationally in gold after city income. The allowances and
exemptions in `unit/upkeep.rs` apply independently of a unit's home city.
A national shortfall can disband a unit. City food and shields never pay
for units already in service. A celebration can reduce waste, but growth
still requires the food box to fill and the city to be below its size limit.

Government economics also use these simulation rules.

- Corruption and waste: the formula lives in
  `crates/civcraft-rules/src/rules/native/waste.rs`, and `city_losses` in
  `crates/civcraft-sim/src/sim/finance/economy/ruleset.rs` gathers a city's facts
  for it. It reads each government's BIQ GOVT corruption class from
  `crates/civcraft-rules/src/rules/native/governments.rs`.
- Pollution: `city_pollution` and `pollution_risk` in
  `crates/civcraft-sim/src/sim/environment/pollution.rs`, reading the BIQ
  `pollution` value of each building in `buildings.toml`.
- Hurry methods and draft limits: the BIQ GOVT `hurrying` and `draftLimit`
  fields on each government in `crates/civcraft-rules/src/rules/native/governments.rs`,
  applied by `rush_cost`/`pop_rush_cost` in
  `crates/civcraft-sim/src/sim/urban/buildings.rs` and `draft_limit` in
  `crates/civcraft-sim/src/sim/military/draft.rs`.

The owner's decisions on the numbers that
`conquests.biq` and the Civilopedia leave open (the corruption formula, the
Civ III pollution model, gold rush at zero shields) are recorded in
[`AGENTS.md`](../AGENTS.md) under "Recorded exceptions: Conquests mechanics
without a definite number (2026-12-10)".

Diplomacy policy parameters live directly in `default_diplomacy()` in
`crates/civcraft-rules/src/rules/policies.rs`: the AI negotiation valuations
(`NegotiationPolicy`) and how often clauses are raised (`ClausePolicy`). What clauses are
worth is in `politics/diplomacy/worth.rs` (DIP-06), their validation and execution in `crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs`,
and the deal term `DEAL_TURNS` in `deals.rs`, as the AGENTS.md exception
"Civ III treaty clauses and espionage unlock" records.

## Campaign actions and effects

The simulation checks actions directly. The generic action table, lookup
index and evaluator have been removed. Nuclear strikes classify their
target from the launcher's map. Paradrops use the unit's movement budget
and launch site. Movement checks the actor before resolving the step.
Promotion uses native experience levels and unit capabilities.

The simulation computes city modifiers directly in
`crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`.
The AI and simulation share `published_building_effects` in
`crates/civcraft-rules/src/rules/engine_rules.rs`. It lists local contributions.
The simulation checks obsolescence, Factory requirements and wonder coverage.
Harbors and Offshore Platforms change water yields before the government
penalty. Tax buildings multiply only the tax share after the slider split.
See the [gameplay differences and evidence](civ3-rules-audit/dependency-replacements.md#city-modifiers).

Technology trades require the recipient to meet the advance's prerequisites
and era requirements. The donor keeps the advance. Accepted trades consume
one random draw for replay compatibility. Rejected trades consume none.

Satellites reveals terrain. Current sight, remembered observations and
submarine detection remain separate. The city clause shares a two-step
neighborhood independent of cultural borders. Naval movement and AI routing
respect the ship's sea and ocean hazards. Coastal safety still matters for
survival and border withdrawals.

Culture totals combine city history with culture retained from lost cities.
Building age, ownership and mobilization affect the culture earned each turn.
Combat uses the simulation's attack and defense calculations, including radar
towers, river crossings and difficulty bonuses against barbarians.

Espionage missions and vassal agreements live in the simulation's
`politics/diplomacy/` modules. They operate independently of the retired
Freeciv spy, diplomat and caravan actions. City output uses one additive
percentage bonus. Government unit support and healing use their own
simulation rules. The Freeciv AI difficulty modifiers are gone.

## Supported states

Unit activity execution remains in Rust. Whether a unit can fortify, found a
city, or perform another supported action comes from its capabilities and engine
action requirements. Combat adds 25% for a fortified unit. Healing is handled by `crates/civcraft-sim/src/sim/unit/unit_recovery.rs`.
Building prerequisites and obsolescence are editable in the building catalog;
the city economy applies building modifiers directly.

This migration preserves these supported states. It does not add an arbitrary
state-transition editor or new building disabled/damaged states. Individual
entities' current states continue to live in campaign saves.

## Policy and settlement rules

AI strategy, diplomacy, vassalage, settlement AI, Great Leader odds, village
outcomes, and barbarian unit selections live directly in Rust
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
