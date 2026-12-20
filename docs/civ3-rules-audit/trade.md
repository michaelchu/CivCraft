# Trade network

Two independent readings of the supplied Conquests program and Civilopedia
(`GCON_Trade`), with the marked steps read a third time.

## Links (TRD-01 to 05)

Each nation keeps which cities its own trade joins (`0x58a680`), then chains the
pairs (`0x58a550`). Cities of any nation not at war with it are links.

1. **Land.** Roads and railroads on any land except that of a nation at war with it
   (`0x5e95c0`). Right of Passage does not matter, nor do units on the road.
2. **Air.** An Airport in both cities, the other one's tile explored (`0x58aab4`).
3. **Water.** A Harbor in both cities and a path of water that is all
   - explored (`0x58c639`, `0x58c67c`, read again),
   - outside the waters of a nation at war with it (`0x58cbe8-0x58cc04`, read again),
   - Sea only with Astronomy or the Great Lighthouse (`0x58cc7a-0x58ccad`, read again),
     Ocean only with Navigation or Magnetism (`0x58cce0`), and
   - without a blockade: a unit with an attack or a defense, of a nation at war with it,
     closes its tile (`0x58c684-0x58c6a7`, `0x579cc0`, read again). Being hidden does
     not matter there.

Only the owner's own advances count, also toward a foreign Harbor.

The program tests blockades in its recount each turn (`0x4ff4f1`) and not in recounts
that an advance or a building starts. Ours tests them whenever it asks. Output,
moods and builds are settled at the end of a turn, so the result is the same there; a
city screen can show a blockade within the turn.

## Trade between nations (TRD-06)

Both capitals, contact, no war, no embargo, and either nation's network joining the two
(`0x56aa60`, then `0x58bde6`, which tests both nations' bits; read again).

## Whether home resources need the capital (TRD-07)

The [paired resource pass](routine-review.md#network-refresh) resolves
the earlier disagreement. The city receives local resources before the
capital test for national accounting. This agrees with the Civilopedia.
Imports arrive through the capital.

## Barbarian ships and Privateers

[TRD-04](follow-up.md#added-after-independent-readings) includes barbarian
combat ships and lone foreign Privateers. A regular combatant in the same
stack takes precedence. Visibility is not required.
