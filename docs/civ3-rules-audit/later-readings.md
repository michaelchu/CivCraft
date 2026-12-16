# Later readings

Two independent readings of the program (`../civ3-evidence/audit30/a`, `b`,
2026-12-16) agreed on these unless noted. Addresses are for the Conquests exe.

## Wealth (LAT-01)

`0x4b7a70` pays the turn's net shields / `shieldCostInGold` (BIQ: 4), or / 2 once an
advance flagged 0x1000 (Economics) is known, and at least 1 if there is any shield.
The stock in the box does not count. Civilopedia `BLDG_Wealth` and `TECH_Economics`
say the same. Example: 13 shields pay 3 gold, 6 with Economics.

## Joining a city (LAT-02)

Test `0x5d0e39`, action `0x5c2320`: the unit has moves and stands in the city, the
city does not need a building to grow (`0x4b8d50`) and its food surplus is not
negative. One citizen of the unit's nationality is added per population point while
there is room; the rest are lost. Civilopedia `PRTO_Settler`, `PRTO_Worker`.
Example: a Settler joining a town of 5 without an Aqueduct makes it 6.

## Advances (LAT-03, LAT-04, LAT-12)

TECH flag 0x400000 (Satellites) marks every tile known (`0x56e1c7`). Flag 0x20000
marks the 19 advances an era does not need: Ironclads has it, Horseback Riding and
Feudalism do not. Flag 0x8000 (Navigation) gates both kinds of map in a deal
(`0x50b8c5`, items at `0x519567`). The Civilopedia names only World maps and states
no condition for Territory maps.
