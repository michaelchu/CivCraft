# Great Leader evidence

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Two agents read the topic
independently on 2026-12-15. The running game was not observed.

## Leaders (LEA-01 to LEA-11, LEA-13)

`0x5cdb10` (after a win), `0x56dd19` (research), `0x5cec20` and `0x5cefc0` (rushing),
`0x5d0956` and `0x5cb5b0` (forming an Army), `0x572320` (names).

1. **Military.** The winner was elite before the battle, is a land unit, is not in an Army and has
   never made a Leader. The loser is not a barbarian. Its strength does not matter. The nation has
   no living Leader of either kind.
2. Chance 1 in 16, or 1 in 12 with the Heroic Epic. Half that when the winner was defending
   or scored a [lethal bombardment kill](three-passes.md#combat-changes).
3. He appears on the loser's tile if the attacker won, otherwise on the winner's. With more than
   one defender on the loser's tile, use the winner's tile. [Filter 6](follow-up.md#what-the-readings-settle-without-a-gameplay-change)
   counts positive defense of the matching land or sea class.
4. **Scientific.** The first nation in the world to research a technology has 3%, or 5% with the
   Scientific trait. He appears in the capital. Without a capital there is none. No limit.
5. Names come from the nation's own list in order.
6. Either Leader finishes an improvement, Small Wonder or spaceship part. Only a Scientific one
   finishes a Great Wonder. Neither finishes a unit. The shields are filled in, nothing else is paid.
7. A Military Leader in a city becomes an Army if `(Armies + 1) × 4` is at most the number of cities.
8. **Age of Science** (`0x5d0ac9`, `0x5688b0`). A Scientific Leader starts it if none is running.
   Science × 1.25, rounded down, for 20 turns. Another Leader can start another later.

**Worked example.** Over 20 elite attacking wins, at least one Leader has a 72.5% chance, or 82.5%
with the Heroic Epic. Defending: 47.0% and 57.3%.

**Civilopedia decision.** The program accepts any city. Its inclusive
end-turn test applies to the calculated rate. The [credit trace](coverage-review.md#research-and-anarchy)
shows that the normal deposit bypasses that multiplier. The earlier
estimate of 21 boosted deposits is unsupported. The Civilopedia governs
CivCraft's capital requirement and 20 turns of increased research.

The computer's Leader code (`0x4622a0`) calls the same check but ignores the answer, so its Military
Leader can finish a Great Wonder. The Civilopedia allows only an improvement or Small Wonder, so ours
refuses it for everyone.

**Our code.** `crates/civcraft-sim/src/sim/military/great_leader.rs`.

## Armies (LEA-12, LEA-14 to LEA-18)

`0x439ac0` (capacity), `0x5d4970` (loading), `0x5cd030` (movement), `0x576740` (requirements).

1. Three units, or four with the Pentagon. They need attack and defense, and cannot leave or
   upgrade. An Army moves as its slowest member plus 1.
2. On a ship, an Army takes 1 slot and 1 more for each member (`0x5cd600`, `0x5d4a6b`): a Galleon
   with one Warrior aboard has room for an Army of two, not three. Nothing joins an Army at sea.
3. The Heroic Epic and the Military Academy need the nation to have won a battle with an Army,
   barbarians included. The Pentagon needs three living Armies. The Civilopedia agrees.

**Our code.** `crates/civcraft-sim/src/sim/military/armies.rs` and
`data/rulesets/civcraft/content/buildings.toml`.

## Golden Age (LEA-19 to LEA-22)

`0x5cdba5` (unit), `0x568a20` (wonders), `0x5e6e64` (tiles).

1. The nation's unique unit beats a non-barbarian, also as a member of an Army.
   The [selected winner](coverage-review.md#city-and-combat-checks) supplies
   the flag. A unique unit elsewhere in the stack does not suffice.
2. Great Wonders in its cities, captured ones included, cover all its traits.
3. Once per game, 20 turns, +1 shield and +1 commerce on tiles that already give 1.

**Conflict with the Civilopedia.** The program includes the city's own tile. The Civilopedia says
"every citizen laborer", so ours stays without it.

**Our code.** `crates/civcraft-sim/src/sim/urban/golden_age.rs`.

[COM-64 and COM-66](three-passes.md#combat-changes) resolve pillage
after attacking and Leader eligibility after lethal bombardment.
