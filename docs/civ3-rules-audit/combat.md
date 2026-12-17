# Combat evidence

See the paired review of [Precision strike target lookup](routine-review.md#precision-strike).

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Two agents read each topic
independently on 2026-12-15. The running game was not observed.

The early worked examples compare against CivCraft at the time of
research. See the [implementation audit](final-audit.md) for current
differences and the [inventory](../CIV3_RULES_AUDIT.md) for build status.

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

**Conflicts with the Civilopedia.** A Barricade keeps the Fortress bit, which
`0x579830` tests first, so the program gives it 50%. The Civilopedia says 100% and
outranks it. No instruction found tests the Military Academy's wonder flag (`0x10000`
at `+0xf8` in the building record). The search covered every such constant, every access
to that field and all callers of the flag helpers. An address computed at run time could
still escape it. The Civilopedia says its armies are "more effective in combat".
The [COM-17 trace](production-and-academy.md#com-17-military-academy)
establishes a sixth in both executable paths and explains the retained approximation.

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

**Foreign healing.** Right of Passage is the agreement tested at
`0x5cd83f–0x5cd8ec`. For field healing it puts an Army on the same
rate as at home. Peace alone is insufficient. See the
[eligibility gates and examples](coverage-review.md#peace-war-and-healing).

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
8. A Cruise Missile (`0x4a9790`) fires 3 shots at one unit: ships first, then aircraft in a
   city, then land units. Only without a target does it pick a citizen or a building.
   It is used up by any strike. Walls only add their defense bonus.
9. Air superiority needs moves to set and uses them all. The interceptor must have moves
   left, then loses them and its order. The AI sets it without using moves.
10. Reconnaissance (`0x5d6330`) uses all moves and never meets air defense.

**Worked example.** A Cannon against a size 10 grassland city with Walls, two fortified
Musketmen and five buildings. Each shot hits a Musketman 52.0%. With both at 1 hit
point, it destroys a citizen or a building 12.2% each.

**Our bug (COM-37, COM-38).** `bombard_attack_power` multiplies strength by
`POWER_FACTOR` (10), but `city_object_bombard_defense` and `terrain_bombard_defense` do
not. A Cannon destroys a building in a size 10 city 76% of the time instead of 24%. The
Coastal Fortress shot in `combat.rs` has the reverse error.

**Our code.** `crates/civcraft-sim/src/sim/mobility/aviation/bombard.rs`,
`mobility/aviation.rs`, `mobility/movement/zoc.rs` and `military/combat.rs`.

[COM-64 to COM-66](three-passes.md#combat-changes) cover pillage,
craters after the last improvement and Leader odds on lethal bombardment.

## Barricades (COM-59)

Civilopedia `GCON_Barricades`, lines 331–38, applies even when the
Barricade is empty. An entering ground unit stops unless it belongs to
the controller or has Right of Passage. Pillaging leaves a Fortress.
See [LAT-05](later-readings.md#units-lat-05-lat-06-lat-09-lat-11) for
the retained zone of control.

## War weariness (COM-61 to COM-63)

`0x4c4660`. Weariness is taken from the same total that luxuries, entertainers and the luxury tax
add to, so they cancel it one for one, and so do spare content faces. The Civilopedia
(`GCON_War_Weariness`) agrees. Its size is the city's size under a Democracy, or half of it under
a Republic or Feudalism, scaled by points per enemy: none to 30, half to 60, full to 120, then
double (one reading).

**Worked example.** Size 8, 2 born content, 4 content faces, weariness 8, 5 luxury faces: 3
content and 5 unhappy. CivCraft gives 1 happy, 1 content and 6 unhappy.

**Points per enemy.** `0x50bbb0` (declaration), `0x50a6f0` (each turn), `0x56f450` (damage).
Two readings agree.

1. Declaring war gives the declarer 60 points if its attitude to the target is Gracious, 30 if
   Polite. The target always gets −30. Neither changes when an ally joins, or when the target was
   caught spying on the declarer. For a human this is a hidden attitude, not the face shown.
2. Each turn both sides add the damage either one noted that turn: 2 for a unit killed; 1 for a
   retreat, a captured unit, a pillaged tile, a building or citizen lost to bombardment, or a unit
   bombarded to exactly 1 hit point; 2 for a colony or outpost; 8 for a nuclear strike; 16 for a
   city, plus 1 if a citizen dies in the capture. Barbarians never count.
3. Then 1 more if any of its combat units is in the enemy's territory. If not, and no visible enemy
   combat unit is in its own, 1 less while above 30. Then 1 more while mobilized.
4. At peace, positive points become 19/20 each turn, unless mobilized. A new war adds to what is
   left. A change of government keeps them.

**What counts.** A nation's notes are cleared when its own turn begins, and computers move after the
human. So what the human loses counts for both sides, but what a computer loses on the human's
turn counts for nobody. Conquering cities does not tire the human. Our `end_turn` runs cities before
computers move, so copy the result and not the order of the steps.

**Worked example.** A size 12 Republic declares war on a nation it is Polite to, loses a unit on
turns 2 and 5, keeps troops in enemy land, and makes peace on turn 8: 31, 34, 35, 36, 39, 40, 41, 38,
36, 34 points. That is 3 unhappy citizens on turns 1 to 7 and none after. CivCraft has none until
turn 7, then 1.

**Effect.** A Police Station removes a quarter of the city's size and Universal Suffrage 1. Negative
points give a quarter of the city's size in happy faces under any government.
