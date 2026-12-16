# Workers and terrain

Two independent readings of Conquests, checked against the installed BIQ
and Civilopedia. Paths in the simulation start at `crates/civcraft-sim/src/sim`.

## Work costs and rates (WRK-01 and WRK-02)

The work order at `0x4639c7–0x4639f6` and the estimate at
`0x5d5550–0x5d557d` multiply TFRM points by the tile's TERR movement
cost (`0x5eb4b0`). A normal native Worker produces two points per turn.
Both readings agree on the arithmetic with high confidence.

| Job | TFRM points | Example turns with one normal Worker |
| --- | ---: | --- |
| Road | 6 | Grassland 3, forest 6, mountains 9 |
| Railroad | 12 | Grassland 6, hills 12 |
| Mine | 12 | Hills 12, mountains 18 |
| Irrigation | 8 | Grassland 4 |
| Fortress or barricade | 16 | Grassland 8 |
| Plant forest | 18 | Plains 9 |
| Clear forest | 4 | Forest 4 |
| Clear wetlands | 16 | Jungle 24, marsh 16 |
| Clear damage | 24 | Grassland 12 |

At `0x5c1d10–0x5c1dfe`, start with GOVT worker rate (Anarchy 1,
Democracy 3, Fascism 4, otherwise 2). Multiply by 1.5 for Industrious,
2 for Replaceable Parts, 0.5 for foreign nationality, and PRTO strength
(1 for Worker). Truncate once and clamp to at least one. A foreign Worker
under Industrious Democracy with Replaceable Parts produces four points,
finishing a flat road in two turns. Civilopedia 615–617, 6629 and
7897–8097 support the modifiers. Matching jobs pool progress at
`0x463ad8–0x463b32`. The exact phase of the initial tick remains open.

`unit/action_rules.rs`, `mobility/movement/activities.rs` and
`environment/terrain_work.rs` now use these costs and rates for supported
land jobs. Five simulation progress units represent one point. This replaces
fixed six-turn roads and twelve-turn railroads, and corrects rounding for
foreign Workers. Existing job availability stays in force. Airfield,
Radar Tower and Outpost each have a one-point record. Their special
dispatch needs separate verification before changing their timing.

## Improvements and clearing (WRK-03 and WRK-04)

Civilopedia 8147–8155 describes irrigation from fresh water or adjacent
irrigation before Electricity. Lines 8186–8199 require a fortress beneath a
barricade and Steam Power, Iron and Coal for rail. TFRM railroad lists tech
44 and goods 1 and 3. Both goods are checked at `0x56af50–0x56b023`.
Each good needs a connected city of the worker's owner. The cities can
differ. The previous road and Steam Power check now also requires both
goods. Civilopedia 8250 includes craters in Clear Damage. The job checks
at 0x56b353 and completion at 0x463db7 give pollution priority. After
pollution, a grassland crater takes a normal Worker another 12 turns.

Civilopedia 8219–8242 describes ten shields for the nearest controlled city
and restoring the terrain under a forest. At `0x463e2c–0x463f9e`, the
program checks that forest was removed and the tile's prior clearing bit
is unset. It searches wrapped neighbor indices 1–20 in order, takes the
first owned city passing `0x4bc030`, credits up to cost and marks the tile
even without a recipient. A box at 18 of 25 reaches 25. Another cut while
marked gives nothing. The simulation now searches its wrapped work radius in distance order,
skipping ineligible builds. Equal-distance ordering remains unverified.
Campaign 0x42 saves spent sites and the terrain under planted forests.
Older campaigns start with empty history. Generated forests use the tile's
stored Grassland, Plains or Tundra base. Other legacy bases fall back to
Plains. Imagined positions omit hidden history.

## Colonies (WRK-05)

Civilopedia 1283–85 and 8207–11 describe a consumed Worker and a connected
tradable resource outside borders. Border expansion absorbs the colony.
The command at `0x4e3a37–0x4e3a46` checks location including reveal tech
(`0x5e6544–0x5e65d6`), then builds directly and removes the Worker
(`0x5c2030–0x5c20d8`). High confidence. Founding now consumes a Worker immediately on a visible
resource. A Worker on Horses must first know The Wheel. Own borders absorb
the colony without an overrun message. Old orders can still finish.

## Strategic resources (WRK-06 and WRK-07)

At `0x60270d–0x602827`, multiply the apparent player count by GOOD
appearance ratio and truncate after dividing by 100. Count supporting TERR
records, weighting water by five. With none skip placement, with one halve
the target, with two or three multiply by 0.75, truncating with minimum
one. With four or more keep the target with minimum two. Eight players
and Iron at 160 with two or three habitats give 12 then 9 attempts.
The follow-up readings confirm Map+15c at 0x55932c–3b2 and
0x55962a–64b counts configured civilizations before generation. Genesis
now targets nine Iron instead of sixteen. Placement can still fall short.
With fewer deposits, Tiny seed 967767389 left a productive capital only one
expansion site. Genesis now uses its existing wider relocation search for
every cramped capital. This is a CivCraft balancing choice.

The scan at `0x4fe000` runs when the turn counter is divisible by five.
At `0x4fe0bc–0x4fe1de` require a tradable resource, colony or land owner,
reveal tech and a valid owner network field (inferred). No mine check
appears. A nonzero GOOD disappearance value N gives one chance in N per
scan. Iron and Saltpeter use 800, Coal and Aluminum 400, Oil 200 and
Uranium 100. The owner reveal decision agrees. The simulation rolls every
turn in `urban/resource_depletion.rs`, about five times as often.

WRK-08. Exhaustion clears the colony immediately (0x5e51aa–51f0,
0x5ea000). The same shuffled order serves three passes for one random
living nation (0x5e5282–56e0). A single worked tile in its territory wins
over ten other owned sites, which beat neutral sites. The citizen work
assignment writes and clears the city ID at tile +0x6c (0x4c2e68,
0x4c33d4). City centers also get the ID (0x572ced). No exclusion for the
old site was found. At 0x60328a–34b6, on the same continent, reject any
neighboring resource and the same GOOD within a square of radius
2 + min(4, (staggered width + height) / 100). A 100 × 100 world checks
80 surrounding tiles. Use TERR habitats. No separate potential shield
flag exists in CivCraft. Stock exhaustible goods have land habitats.
We preserve deterministic tile hashes for sampling and use the game's
continent labels. The Civilopedia supplies no alternative placement order.

## Rivers (WRK-10 and WRK-11)

Civilopedia 7811–15 and 8159–61 put rivers on edges and permit roads on
land. Engineering enables bridging (6161). Both readings found no advance
in TFRM Road at 0x56b341–56b56d. The old Freeciv bridge prerequisite
incorrectly stopped a Worker from connecting Ivory on a riverbank.

At 0x58ce18–cf8d, rail and road movement check the crossed edge and TECH
flag 4. Without Engineering, a crossing uses ordinary terrain cost
(0x58d0a4), charged at 0x5c7f2d. A two-move unit entering grassland
retains one move. With connected roads and Engineering the same step
costs one third. CivCraft uses six fragments per move instead of three.
Live, observed, normal and worker route costs share this bridge check.
Movement in third-party territory and incomplete legacy edge data are
separate questions.
