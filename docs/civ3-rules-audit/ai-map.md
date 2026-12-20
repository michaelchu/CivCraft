# AI decisions and generated maps

See the paired review of [Scenario placement and reveal](routine-review.md#placement-and-reveal).

Both independent readings used the original Conquests program, BIQ and
Civilopedia. These are specific boundaries, not complete AI or generator parity.

## Government and first production

At 0x4466f0 the first strict maximum in eligible GOVT order wins. 0x4464c0
adds per city eight each for no tile penalty and bonus commerce, military
police capacity and corruption grade (12, 8, 4, 2, 0, 4). Subtract upkeep
and wartime penalties scaled by government weariness (0, 2, 4 or 8 per
city per enemy at thresholds above 30, 60 and 120). High weariness
governments are barred at an average of 90. Favorite and shunned
governments have sign-sensitive eighth adjustments. Four Republic cities,
four unit upkeep, eight building upkeep and one war at 61 points give
68 before preference, 76 if favored. See Civilopedia 468–470 and 545.

Review at 0x446800 starts with a random denominator of 64 or 128 in a
Golden Age. Religious, foreign relations, wars and weariness modify it.
The nonreligious delay at 0x446799 is 16 plus anarchy. The choice is made
again when the anarchy ends (0x568c20). A chosen next war target counts
as a war only for the first halving (flag 0x20). Receiving an advance that
a government requires goes straight to the change at 0x446760, without
the random number (0x56df58). CivCraft follows this
since 2026-12-16 and reads that flag from its own war plans.

The founding call 0x4b5a7b sets the shortcut flag at 0x438a90. When
production restrictions allow and no land defender is present, 0x42da80
selects the cheapest legal defensive or offensive unit. A Warrior costing
10 beats a Spearman costing 20. A tie favors defense, then earlier PRTO.
0x438b0a counts positive-defense ground units without an owner filter.
With exactly one defender, 0x438c98–438d38 additionally requires at
most two cities including this one, size one, zero food stored, more
than one net shield and no war or planned war against a living rival.
CivCraft uses contacted wars and AI war plans. Two defenders bypass
the shortcut. For example Sumeria receives its legal Enkidu Warrior
instead of the unavailable Warrior. The [LAT-19 review](production-and-academy.md#when-the-contest-runs)
also confirms the shortcut after completion with an empty queue.
At 0x571528 transfers bypass the shortcut. Special scenarios and
nondefault production restrictions remain separate.

## Production and field decisions

The [archived formulas](archive-30-42.md) and
[paired production checks](coverage-review.md#production-decisions)
separate the emergency choice above from normal scoring. The follow-ups
cover [concurrent wonders](coverage-review.md#wonders-workers-and-ships)
(AI-04), [SDI valuation](coverage-review.md#spare-defenders-and-aircraft)
(AI-05) and the [defender sequence](coverage-review.md#defender-sequence-and-map-queries)
(AI-06 and AI-07). The [last production checks](routine-review.md#warships)
cover warship demand (AI-08), tactical nuclear orders and the financial
veto (AI-09). All six changes apply to computer decisions. The player
production menu retains its separate eligibility checks.

## Maps

WSIZ and opponent slots set the configured player count before generation.
See [strategic targets](workers.md). At 0x5fc7f2 the standard ocean choices
use percentile pairs 82/67, 72/57 and 62/47. These are cutoffs in a
128 by 64 fractal sample before neighbor filtering. At 0x5fd560 the three
ages give a 6, 4 or 2 percent chance of Volcano among mountain candidates.
At 0x6011a0 latitude, noise and water proximity affect biomes.
Civilopedia 7535–46 and 7577 describe terrain without thresholds.

At 0x5fe9c0–5ff1b2 the first two passes require continents of at least
75 tiles, the next three 37. Same-continent minimum spacing is full through
pass two, half through five and absent from pass six. WSIZ Standard uses
12, so pass 3 rejects distance 6 and allows 7. Placements carry over.
Until as many starts are placed as there are luxury types, pass 0 allocates
one seat per type to the continent of its first deposit in tile order.
Both audit25 readings agree that even pass 7 excludes
the two edge rows, water, villages, existing starts, cities, units, camps
and colonies (0x5fedf4–5feecf). The latter four do not yet exist in Genesis.
MAP-04 keeps villages intact. Genesis no longer holds back sites for the
roster: a nation without a place is left out.

Positive location scores are required before pass seven. The site score,
coastal quota, seats and nations are settled and built as MAP-03, see
[later readings](later-readings.md). For terrain
Genesis uses continuous geology and climate. Its volcanic
candidate set and land fractions have different meanings from these
percentiles. No direct numeric substitution was made there. Civ III's own
generator stands beside it as an option (MAP-02), see
[later readings](later-readings.md).
