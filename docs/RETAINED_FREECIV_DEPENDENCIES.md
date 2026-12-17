# Retained Freeciv dependencies

CivCraft uses its own [campaign data and compiled rules](RULESET_CONFIGURATION.md).
No build, game mode or test requires the Freeciv server, source checkout or artwork.
The old comparison launcher and its external engine flags have been removed.
For upstream terms and source revisions see [Freeciv notices](../FREECIV.md).

## What remains in the game

| Area | What CivCraft uses | What a change must preserve |
| --- | --- | --- |
| Random draws | The [campaign RNG](../crates/civcraft-rules/src/random.rs) retains the 56-word generator for existing campaigns and historical vectors. | Preserve cursor positions, rejection sampling and the old research draw order. |
| Movement | Surface routing uses a new frontier. Some transport, fuel and action costs retain earlier policies. | Compare legal destinations, hazards, movement classes and remaining movement. |
| Military planning | Escort selection and garrison aggregation changed. Some vulnerability weights, guard links and production advice remain inherited. | Preserve observer permissions, reciprocal links and threat units used by production. |
| Actions and effects | The [generic action and effect tables have been removed](civ3-rules-audit/dependency-replacements.md#city-modifiers). Nuclear targeting, the disorder threshold and irrigation still retain earlier policies. The remaining [predicates](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs) need individual provenance review. | Preserve scope, stacking, rounding and projected positions. |
| Persistence | Some older mechanics still occupy positions in [campaign saves](SAVE_COMPATIBILITY.md). | Keep old fields readable and preserve each field's existing round-trip or reset behavior. |

## Recent replacements

New games use a separate campaign stream. Genesis uses wrapped coastal
noise and shuffled eligible sites. The city manager uses tile priorities
and forecast-based job changes. See [evidence and design choices](civ3-rules-audit/dependency-replacements.md).
These changes leave the upstream notices in place.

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
