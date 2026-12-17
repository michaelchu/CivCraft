# Movement

See the paired review of [Telepads and selection](routine-review.md#telepads).

Two independent readings of the supplied Conquests program, BIQ and Civilopedia.
Where they disagreed, a third check of the same address settled it. A move is
three thirds (RULE road movement rate, `0x9e9ac8`).

## A step's cost (MOV-01, MOV-03, MOV-06)

`0x58cd7f-0x58d261`, the first that applies:

1. A railroad on both tiles is free and a road on both costs a third. The crossed
   edge has no river, or the nation has Engineering, and each tile is unowned,
   ours, or of a nation that gave us Right of Passage (`0x58ce5d`). Peace alone is
   not enough (Civilopedia 1268). Vassals and masters keep each other's roads, as a
   custom rule.
2. A unit whose PRTO `ignoreMovementCost` names the terrain pays one move
   (`0x5cb3b0`): Keshik and Chasqui Scout on Hills and Mountains (Civilopedia 2493,
   3928).
3. The terrain's own cost.

A land unit that steps from a water tile to a land tile has all its moves used
(`0x5c7f3d-0x5c7f6c`). One reader thought ours already did this; a test showed it
charged one move. Leaving a ship docked in a city is an ordinary step.

Examples: a Horseman on roads pays a third per tile at home and a whole move in a
peaceful neighbour's Grassland. Cavalry landing on a beach has 0 left.

## Moves a turn (MOV-02, MOV-04, MOV-05)

`0x5dceb0` gives the printed moves, and for ships one for Seafaring and one when
the count of wonders with the sea movement flag is above 0 (`0x5dcef4-0x5dcefd`),
so the Great Lighthouse and Magellan's Voyage share one bonus. Nothing there reads
damage, terrain or Nuclear Power. An Army is as fast as its slowest unit plus one.

## Wheeled units (MOV-07)

`0x5dbe89-0x5dbfa9` refuses Mountains, Jungle, Marsh and Volcano unless both the
tile left and the tile entered have a road. A city of their own nation is always
open. Nothing there looks at a Fortress.

The later [LAT-06 reading](later-readings.md#units-lat-05-lat-06-lat-09-lat-11)
settles the ship corner test. See LAT-05 there for Barricades and
[combat](combat.md) for zones of control.

## Airlifts and paradrops (MOV-08, MOV-09, MOV-10)

An airlift (`0x5d3c40`, `0x5d2090`, `0x5d3d20`) leaves a city whose Airport has not
sent a unit this turn, for another of the nation's cities with an Airport (the
search tests the same building flag, `0x536644`). Only the departure is marked as
used, there is no range, and the unit has no moves left. Example: Airports at A and
B each send one unit a turn and receive any number. The nation's own
Airfields do the same in both directions: the record at `+0x30` marks one that has
sent its unit. Ours is `Simulation::airfields_used`, saved from format 0x44.

A paradrop (`0x5d0040`, `0x5d1fd0`, `0x5d0270`) needs a unit that has not moved, on an
Airfield or in a city with an Airport (Civilopedia 2999-3001). A tile with a foreign
unit in sight is refused. Water, an unseen foreign unit or any foreign city destroys
it, since a city's owner holds the tile even without a garrison (`0x57a1ea`). It has
no moves after landing (`0x5d0498`).

A drop may also aim at land never explored (LAT-36,
[`later-readings.md`](later-readings.md#airdrops-lat-36)).
