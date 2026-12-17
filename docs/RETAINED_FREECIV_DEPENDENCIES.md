# Retained Freeciv dependencies

CivCraft builds and runs without the Freeciv reference checkout. The
comparison tools use the `reference/freeciv` submodule. The game uses its
own [campaign data and compiled rules](RULESET_CONFIGURATION.md).
Freeciv references in source comments often identify the origin of an
algorithm or the behavior that a comparison test checks.

## What remains in the game

| Area | What CivCraft uses | What a change must preserve |
| --- | --- | --- |
| World generation | Genesis uses [fractal shore detail](../crates/civcraft-mapgen/src/mapgen/genesis/shores/detail.rs) and [resource sampling](../crates/civcraft-mapgen/src/mapgen/genesis/resources/placement.rs) derived from Freeciv. | Keep the generator, seed, topology and draw order fixed when comparing maps. The Conquests generator follows a separate path. |
| Movement | [AI routing](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs) and [pathfinding action estimates](../crates/civcraft-sim/src/sim/mobility/pf_actions.rs) use inherited search policies. | The simulation checks actual move legality. Preserve Civ III unit classes, wheeled restrictions, crossing costs, naval hazards and aircraft range. |
| Citizen assignment | The [city manager](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs) searches groups of equivalent assignments for the AI and governor. | Compare city yields, mood and specialist output, including corruption, waste and government effects. |
| Military planning | [Threat assessment](../crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs) and [escort selection](../crates/civcraft-sim/src/sim/agents/guards.rs) retain parts of the Freeciv AI. | Preserve observable information, legal destinations, unit capabilities and escort eligibility. |
| Actions and effects | [Requirement evaluation](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs) interprets compiled tables using inherited ranges and predicates. The [effect table](../crates/civcraft-rules/src/rules/engine_rules/effect_table.rs) contains 94 campaign rows. | Preserve condition scope, stacking, integer rounding and the distinction between the actor's current and projected tile. |
| Persistence | Some older mechanics still occupy positions in [campaign saves](SAVE_COMPATIBILITY.md). | Keep old fields readable and preserve each field's existing round-trip or reset behavior. |

## Gameplay ownership

Civ III unit capabilities come from the unit catalog. The simulation owns
combat, aviation, research and economic transitions. The custom
[espionage](../crates/civcraft-sim/src/sim/politics/diplomacy/espionage.rs)
and [vassalage](VASSAL_STATES.md) systems persist through diplomacy records.
They operate independently of the removed Freeciv agent actions.

Before removing an inherited identifier, trace both direct callers and
table lookups. Check AI planning, observed and imagined views, and old save
layouts. A name can remain in a comparison fixture or a historical report
after its gameplay code is gone. Preserve attribution and evidence when
updating descriptions of current behavior.
