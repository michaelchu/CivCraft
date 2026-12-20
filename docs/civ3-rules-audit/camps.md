# Barbarian camps

Civilopedia lines 575–588 distinguish recurring aggressive camps from
passive village encounters. The two independent Conquests readings agree
on the numerical rules below. The BIQ RULE choices are Warrior (6),
Horseman (11) and Galley (29). Paths start at `crates/civcraft-sim/src/sim`.

## Ordinary activity (CAMP-01)

At `0x56c5a0–0x56c61d`, N counts active civilizations excluding barbarians,
C counts cities and A is the final barbarian activity. Require positive
activity and C ≥ 2N. In map order, each camp rolls a one-in-eight chance
while the global barbarian land count is below 2NA. Spawn a Warrior up to
and including C = 4N, then a Horseman. After that threshold, separately
roll one in eight while the naval count is below floor(NA/2) and attempt a
Galley in adjacent water with more than 20 connected tiles
(`0x56c69e–0x56c8f6`). At eight nations and activity two, ordinary spawning
starts at 16 cities and changes at 33. The limits are 32 land and 8 sea.

## Camp creation and dispersal (CAMP-02)

If fewer than N camps remain after ordinary activity, try to add one
(`0x56c923–0x56c945`). Sample up to floor(tile count / 16) random sites,
excluding polar rows, water, huts, cities, colonies and continents smaller
than 75 tiles. Require a city on that continent. Reject a site with any unit
on it, or with another nation's unit that has attack or defense within two
steps (`0x56bb31`, `0x579cc0`). With S = map width in half-tiles + height, no
camp may stand within 2 + min(S/50, 4) steps and no tile within
1 + min(S/200, 4) steps may be owned (`0x602d84–0x602ed9`). At 60 by 60 in
Civ III coordinates these are 4 and 1. Start with two Warriors
(`0x56bd57–0x56bd8b`). Earlier audits said one; two later readings agree on
two. The original also rejects tiles flagged as starting locations (inferred),
which CivCraft does not record.
Dispersal still pays 25 gold once on entry (`0x571db0–0x571e58`,
`environment/camps.rs`).

## Era uprisings (CAMP-03)

After turn zero, trigger when an advance moves a civilization into an era
occupied by exactly two living civilizations including itself
(`0x56def8`, `0x56a448–0x56a492`). With positive activity, attempt one new
camp per shortfall below N. Each resulting camp attempts 8A Horsemen and
a conditional Galley without ordinary caps (`0x56bda0–0x56c104`). Six camps
at N = 8 and A = 2 give two placement attempts and 16 Horsemen per camp,
128 total if both succeed.

## Implementation and limits

`urban/uprisings.rs` and `science/research.rs` replace the turn-60 random
raids and government risk roll. Tests cover the thresholds above, global
land limit, two entrants and the 20/21 water boundary. High confidence
on arithmetic. Trigger interpretation and placement have medium confidence.
The setup mapping uses inactive None and Sedentary, then 1/2/3 for Roaming,
Restless and Raging. The [follow-up](follow-up.md#what-the-readings-settle-without-a-gameplay-change) checks label order and the remaining setup limits. CivCraft also rules
out impassable land. Tribe naming uses the village helper.
Ship direction, blocked spawns, movement timing and the city chosen for
the viewer's single uprising notice remain uncertain.

## Tribal experience (CAMP-04)

Civilopedia 1450–63 identifies tribal recruits as Conscripts. The installed
EXPR records give 2 HP at rank 0 and 3 HP at rank 1. Both audit27 readings
confirm that creation defaults to Regular at 0x5ca5ab. Writes to Unit+0x44
set rank 0 for camp defenders (0x56ba3d, 0x56bd7b), recurring land units
(0x56c789), uprising Horsemen (0x56bf40), uprising and ordinary Galleys
(0x56c08b, 0x56c8ff), mercenaries (0x5680d1) and hostile village Warriors
(0x568657). A hostile Warrior and a Galley each begin with 2 HP. A village
Settler retains rank 1 at 0x567fa6–567fbf. Ordinary creation is unchanged.
