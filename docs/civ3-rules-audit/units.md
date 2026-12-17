# Units

**UNT-11.** Select a unit and press Shift-U to quote every eligible unit
of that type in the nation. The Military Advisor asks once for the total
price. Cancel to keep the entire treasury. See the [eligibility and
execution checks](routine-review.md#upgrade-all) and the [passenger
and transport rules](power-and-renewal.md#unt-11-upgrade-cargo).

Two independent readings of the supplied Conquests program, BIQ and
Civilopedia. Paths start at `crates/civcraft-sim/src/sim`.

## Upgrades, training and ships

At 0x5cf1c0–2d6 a city needs the BLDG training flag for the old PRTO
class. Barracks (including Sun Tzu on its continent), Harbor and Airport
also train Veterans at 0x4b7120 and 0x4c040a. Civilopedia 4280, 4669,
4703 and 5157 confirm these. `unit/veterancy.rs` shares the check with
`unit/upgrades.rs`. Ordinary training already matched. Civilian rank display
and alternate successor strategy selection at 0x4c7c50 remain open.

0x5766b0 applies the DIFF production factor separately to both PRTO costs.
0x5cf070–1b2 multiplies the increase by RULE 3, halves for Leonardo
(Civilopedia 5254), then divides AI prices by 4 on Monarch, 6 on Emperor
or 8 above. Truncate at each step. Warrior to Swordsman costs a human
60, or 30 with Leonardo. Monarch AI pays (27 − 9) × 3 / 4 = 13.
0x5cf41c caps rank at Veteran and spends movement. See UNT-09 below for restored health. Cargo transfer remains open.

At 0x5d65b0–6727, Sea and Ocean use separate PRTO and TECH flags.
Civilopedia 3342–43, 5065, 6273, 6332, 6395. Astronomy or Lighthouse
protects Sea. Navigation or Magnetism protects Ocean. A Galley with
only Navigation still risks Sea. The existing loss odds in
`environment/sea_hazard.rs` match one in two, one in four for Seafaring.

Health (UNT-09): `0x5cf2e0–0x5cf4f6` builds a new unit, copies owner, name,
fortified state, nationality and rank, and never the damage at Unit+0x4c, which
`0x5ca5b5` starts at zero. None of the six callers restores it. Two readings
agree. Example: a Veteran Warrior with 1 of 4 HP becomes a Swordsman with 4.

## Nine-tile event

Civilopedia 1590, 3290, 3312, 5383 and 5749 describe pollution, diplomacy,
the global prerequisite and the SDI wonder. At 0x5c2697 and 0x5c2978
one draw from four serves the first qualifying owner. Three outcomes
cancel the event. Neither reading found another draw for the tactical
variant in this path. Eligibility outside ordinary games remains uncertain.

0x5c2a9e–2b91 checks only the central city's improvements, with one
chance in two per eligible improvement. 0x4ba210 excludes wonder,
Palace and growth flags. Size seven becomes four at center or six on an
adjacent tile. At 0x5c2fc0–3199 skip nuclear types and Army members.
Zero defense or one remaining land or sea hit point gives no survival.
Otherwise one result of three keeps the unit with half its current
health rounded down, minimum one. See `military/nuclear.rs`. Airfield
and cargo exceptions remain open. [Meltdown](environment.md#nuclear-plant-meltdown-env-03)
has separate effects and uses the prior disorder flag.
