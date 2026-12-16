# AI decisions and generated maps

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
The nonreligious delay at 0x446799 is 16 plus anarchy. The identity of
one diplomatic flag remains uncertain. CivCraft retains its expressly
custom situational government advisor.

The founding call 0x4b5a7b sets the shortcut flag at 0x438a90. When
production restrictions allow and no land defender is present, 0x42da80
selects the cheapest legal defensive or offensive unit. A Warrior costing
10 beats a Spearman costing 20. A tie favors defense, then earlier PRTO.
The single defender exception depends on food, production and relations.
The normal chooser at 0x42e430 scores buildings and units separately.
CivCraft starts with Warrior and uses its own advisors. General scoring,
the policy-mask mapping and all callers are still incomplete.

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
12. Positive location scores are required before pass seven. The complete
site score, coastal quotas and final assignment remain open. Genesis
uses continuous geology, climate and its own site scoring. Its volcanic
candidate set and land fractions have different meanings from these
percentiles. No direct numeric substitution was made there.
