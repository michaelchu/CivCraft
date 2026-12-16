# Units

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
0x5cf41c caps rank at Veteran and spends movement. The existing proportional
health and cargo rules remain pending verification.

At 0x5d65b0–6727, Sea and Ocean use separate PRTO and TECH flags.
Civilopedia 3342–43, 5065, 6273, 6332, 6395. Astronomy or Lighthouse
protects Sea. Navigation or Magnetism protects Ocean. A Galley with
only Navigation still risks Sea. The existing loss odds in
`environment/sea_hazard.rs` match one in two, one in four for Seafaring.
