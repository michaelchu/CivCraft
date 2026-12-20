# Villages

Two independent readings agree on the draw, eligibility gates, gold amounts and
hostile spawn limit. Civilopedia lines 575–588 distinguish one-time villages
from recurring camps. Lines 611–612 describe friendlier tribes for Expansionist
civilizations. The numeric rules below come from Conquests.

## Outcome distribution

At `0x567740–0x56781d`, roll from 0 through 19. The row is the leader's
difficulty index plus one unless Expansionist. Chieftain is index 0 and Sid
is 7. For computer seats CivCraft uses Regent, the usual computer level.
The first six columns at `0x7497b8–0x74986c` hold cumulative upper bounds,
with a fallback code at `0x749890`. These are counts before eligibility.

| Row | City | Tech | Gold | Settler | Map | Mercenary | Hostile | Deserted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 2 | 7 | 3 | 3 | 2 | 2 | 0 | 1 |
| 1 | 2 | 6 | 3 | 3 | 2 | 2 | 2 | 0 |
| 2 | 2 | 5 | 2 | 2 | 2 | 2 | 5 | 0 |
| 3 | 1 | 4 | 2 | 2 | 2 | 2 | 7 | 0 |
| 4 | 1 | 3 | 2 | 2 | 2 | 2 | 8 | 0 |
| 5 | 1 | 2 | 1 | 1 | 1 | 1 | 13 | 0 |
| 6 | 0 | 1 | 1 | 1 | 1 | 1 | 15 | 0 |
| 7 | 0 | 0 | 1 | 0 | 1 | 1 | 17 | 0 |
| 8 | 0 | 0 | 0 | 0 | 1 | 1 | 18 | 0 |

At `0x568730–0x568812` a nonbarbarian visitor consumes the village. A rejected
outcome draws again at `0x5686f4`. For an ordinary Regent player, if only
the city outcome fails, hostile tribes account for 7 of the 19 remaining
draws. Expansionist Regent uses row 2 and rerolls all five hostile draws.
Elimination rules in Conquests bypass the city threshold and assign its draws
to technology. CivCraft has no corresponding game option.

## Effects

- Gold at `0x567911–0x567973` requires no resource. Turn 49 grants 25 and
  turn 50 grants 50. BIQ RULE defaultMoneyResource is −1.
- Map at `0x567a91–0x567b83` checks offsets 1 through 76 from
  `0x5f66a0–0x5f6861`. This covers a nine-by-nine square except the center
  and four corners. Each home-continent or Coast tile has a three-in-four
  reveal chance. CivCraft treats lakes as Coast and shares the resulting
  terrain memory through its existing map system.
- City at `0x567c32–0x567d75` requires Expansionist, an existing city, a
  valid site, and distance greater than three. Both city and Settler require
  at most the truncated world average city count. Two cities among eight
  shared by four civilizations qualifies. Settler at `0x567f32–0x567fb1`
  also checks two leader counts interpreted as Settlers held and in
  production. BIQ RULE startUnit1 is Settler.
- Technology at `0x56818d–0x568332` requires an available Ancient advance.
  The current research target is the fallback.
- Hostile at `0x56841a–0x56868c` requires a city, military, distance over one
  step from a city and a non-Expansionist entrant without All Terrain as
  Roads. The BIQ PRTO ability applies to Explorer and Conquistador. Each
  available adjacent land tile succeeds on a nonzero draw below four minus
  the number already created. Draws 3, 2, 1 create three Warriors (BIQ RULE
  basicBarbarian). Further draws below one cannot succeed. Zero Warriors
  means reroll. Neither a camp nor a ship is created.

## Remaining limits

Confidence is high on the arithmetic and medium on city search filters,
the two Settler counts, military count and exact spawn exclusions. CivCraft
uses its standard founding checks, nearby cities, military classification,
empty land, and retains its no-barbarian option. It selects a hostile name
within the visitor's culture group of 15, using camps to approximate occupied
names. Other outcomes still use the full name list. Random draw order and
visibility side effects may differ. At 0x56818d–568332 and 0x56d780 non-current advances must have depth
at most four including the advance itself. The Republic is level four.
All stock Ancient advances fit. Current research bypasses that filter
as a fallback. The minimum of AI evaluation (0x44ab10) plus a roll
below 100 wins, ties in TECH order. See [the shared valuation](diplomacy.md) for the
stock evaluator. Current research receives no draw.

At 0x568086 and 0x56b840 a random index starts a wrapping PRTO scan.
141 records give stride one. Only records 6 and 11 have the barbarian
availability bit (0xfdffffff and 0xffff7fff). These non-wheeled land
units require Ancient era. Sumeria lacks Warrior and Iroquois lack
Horseman. Starting at 7 checks Horseman first. Three copies in one
nation qualify among three living nations. Each nation without a copy
contributes one if able to build it. The [leader check](follow-up.md#added-after-independent-readings)
now uses national eligibility even without a local supply of Horses. No candidate means reroll. No
Civilopedia entry supplies a conflicting distribution.

The table and exhaustive count test are in `civcraft-rules/src/rules/native`
under `settlements.rs` and `tests.rs`. The effects, worked tests and map
memory updates are in `civcraft-sim/src/sim/environment` under `villages.rs`,
`villages/tests.rs` and `observed_map.rs`.
