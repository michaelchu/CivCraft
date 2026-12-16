# Combat evidence

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Two agents read each topic
independently on 2026-12-15. The running game was not observed.

## Odds and defense (COM-01 to COM-18)

`0x4a7a90` (odds), `0x4ac060` (battle), `0x579700` and `0x579830` (defense bonuses),
`0x4c86a0` (buildings), `0x4a82f0` (defender), `0x5cb670` and `0x5cba10` (Armies).

1. Each side's strength is its stat × (100 + the sum of its bonuses).
2. `odds = defense × 1024 / (attack + defense)`, kept between 1 and 1023. Each round
   draws 0 to 1023. At or above the odds, the defender loses 1 hit point, otherwise the
   attacker does. Damage never changes the odds. A new Army member does.
3. Defense bonuses: terrain, city size (50 from size 7, 100 from 13), the best
   building (Walls 50 up to size 6, Civil Defense 50), Fortress 50, Barricade 100, river 25
   across the river only, fortified 25 for land units, Radar Tower 25. A city with a
   resister gets no size or building bonus.
4. A bonus against barbarians, by difficulty, applies to attack and defense. The AI uses
   Regent's 200.
5. The defender is the unit with the highest defense × fortified bonus × hit points. Army
   members, aircraft, ships in port and units without defense are excluded.
6. An Army member fights with its stat plus a sixth of the sum over all members. Hit
   points are one pool, split into near-equal shares.

**Worked example.** Veteran Swordsman against a fortified regular Spearman in a size 8
hill city with Walls, across a river. Bonuses are 50 + 50 + 25 + 25, so 300 against 500.
The attacker wins a round 37.5% and the battle 40.4%. CivCraft gives 24.4% and 16.0%.

**Our code.** `crates/civcraft-sim/src/sim/military/combat.rs` and `armies.rs`, and the
defense rows of `crates/civcraft-rules/src/rules/engine_rules/effect_table.rs`.

**Not settled.** Whether the program counts a Barricade as a Fortress (it tests the
Fortress first at `0x579910`). Nothing was found that reads the Military Academy flag.

## Retreat, promotion, healing (COM-19 to COM-36)

`0x4ab57a` (who), `0x4ad125` and `0x4adc38` (roll), `0x5ce700` (where), `0x5cdb10`
(promotion), `0x5cd780` and `0x5cd900` (healing), `0x5c5670` (capture), `0x5ce597`
(enslaving).

- A unit is fast with 2 or more maximum moves. If both are fast, neither retreats. A
  defender in a city cannot. Barbarians never do. A loaded Army counts as fast.
- The roll comes once, after a lost round that leaves exactly 1 hit point while the
  opponent has more. If it fails, the battle goes on.
- A defender tries the tile directly away, then one step clockwise, then one
  counterclockwise. It prefers one without an enemy next to it. Water, villages and
  foreign units rule a tile out.
- A failed promotion roll sets a flag that makes the next win promote. It clears at
  the start of the unit's next turn.
- Healing per turn: full in a city with the right building, 2 in another city, 1
  elsewhere. With `H` the Army's maximum hit points less 1, an Army heals H/2 in a city,
  H/3 in its own or neutral land and H/4 in foreign land. Battlefield Medicine raises
  these to 2H/3, H/2 and H/3.
- A second attack in a turn needs Blitz (`0x5c47a1`).
- Enslaving succeeds 33 times in 100: Javelin Thrower (Worker), Privateer and
  Man-O-War (a ship of the same type).

**Worked example.** A veteran Horseman attacks a regular Spearman, at even odds each
round. It wins 62.0%, retreats 18.1% and dies 19.9%. CivCraft gives 65.6%, 10.9% and
23.5%.

**Our code.** `crates/civcraft-sim/src/sim/military/retreat.rs`, `combat.rs` and
`armies.rs`, `unit/unit_recovery.rs`, `unit/veterancy.rs` and
`mobility/movement/capture.rs` in the same `sim` folder.

**Not settled.** Which treaty allows healing in foreign land (probably Right of
Passage).

## Bombardment, zones of control, air (COM-37 to COM-58)

`0x4aa6f0` and `0x4a9290` (cities), `0x4a90a0` (tiles), `0x4a8bb0` (target unit),
`0x4a86e0` (defensive shot), `0x4ae370` (zones of control), `0x5c5180` (stealth attack),
`0x5d5700` (air defense).

1. A shot hits with strength / (strength + defense). A unit fires its full rate of fire.
2. Land guns against a town with Walls, and ships against a Coastal Fortress, fire at
   that building first (8 × the tile's bonuses). The attack then ends. Aircraft ignore both.
3. Land and sea guns then hit the strongest unit that can be damaged. With none left, a
   coin flip picks a citizen or a building, with defense 16 × the tile's bonuses.
4. Aircraft pick citizen, building or unit: 1, 1 and 2 in 4 for up to 4 units, 1, 1 and
   3 in 5 for up to 8, and 1, 1 and 4 in 6 above.
5. Wonders, the Palace, Aqueducts and Hospitals are never destroyed. A size 1 city loses
   no citizen.
6. Zones of control: one unit must touch both the tile left and the tile entered. It
   needs the BIQ flag, or to be in an Army, a Fortress or a town with Walls. The
   strongest fires once for 1 hit point, never the last.
7. Air defense runs in order: SAM, the 4 best anti-air units at
   AA / (AA + 5 × D × (experience + 1)), with regular as 1, then fighters.

**Worked example.** A Cannon against a size 10 grassland city with Walls, two fortified
Musketmen and five buildings. Each shot hits a Musketman 52.0%. With both at 1 hit
point, it destroys a citizen or a building 12.2% each.

**Our bug (COM-37, COM-38).** `bombard_attack_power` multiplies strength by
`POWER_FACTOR` (10), but `city_object_bombard_defense` and `terrain_bombard_defense` do
not. A Cannon destroys a building in a size 10 city 76% of the time instead of 24%. The
Coastal Fortress shot in `combat.rs` has the reverse error.

**Our code.** `crates/civcraft-sim/src/sim/mobility/aviation/bombard.rs`,
`mobility/aviation.rs`, `mobility/movement/zoc.rs` and `military/combat.rs`.

**Not settled.** Craters from bombardment, and the Cruise Missile routine in detail.
