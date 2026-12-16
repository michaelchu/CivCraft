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

## Units (LAT-05, LAT-06, LAT-09, LAT-11)

A Barricade keeps the Fortress bit of its tile, so a unit on one has a zone of
control (`0x4ae370`).

`0x5dbb50` refuses a ship's step from water to water in the four directions that
cross a corner (E, S, W, N) when neither tile beside the corner is water. The same
test comes before an attack (`0x5c4620`). Example: from (10,10) to (12,10) with land
at (11,9) and (11,11) is refused; one of them water is enough. Unknown tiles do not
close a route in ours.

`0x5c5670` gives a captor a unit without a defense. One that cost citizens comes as
that many Workers. Any other is kept only if the captor's civilization may build the
type and knows its advance (`0x576c60`, called at `0x5c65be`); resources do not
matter. Otherwise it is destroyed. Example: a Cannon taken by a nation without
Metallurgy is gone.

`0x5cae50` adds a disbanded unit's shields to the city it stands in.

## Spaceship and United Nations (LAT-14, LAT-15, LAT-16, LAT-20)

A spaceship part needs the builder's own Apollo Program (`0x576a64`; Civilopedia
`BLDG_Apollo_Project`: "enables the civilization"). Losing the city that has it
closes the parts again.

A computer holding the United Nations calls a vote only if itself and the nations
Gracious towards it are more than half of the living ones (`0x443920`). Example: with
eight nations it needs four friends. A computer votes for the candidate it likes
best, the first of equals, and only if Polite or Gracious (`0x443990`); otherwise it
abstains. Our attitude comes from our own trust scale, not the program's points.

The program has no launch order: ten parts win at the end of the round (`0x4fad70`).
The Civilopedia speaks of launching, so ours keeps the order.

## Hidden nationality (LAT-10)

Two units are enemies when their nations are at war or either hides its nationality
(`0x564e30`); in stock only the Privateer does. Attacking with or against one skips the
declaration of war (`0x5c3f50`; Civilopedia `PRTO_Privateer`). A city of a nation at
peace still cannot be attacked (`0x5c48d8`). Example: at peace, a Privateer sinks a
Frigate at sea and the peace holds; the same Frigate in port is safe.

Not built: the program also adds 1 to the victim's grievance, worth at most 10
attitude points, and our trust scale has no agreed equivalent (DIP-06). Bombarding at
peace and the Coastal Fortress's shot at a Privateer are unsettled.

## When moves come back (LAT-13)

A computer's units get their moves back just before it moves (`0x4ff36a`), a person's
only as the person's turn opens, after every computer (`0x4ff135`). Example: Air
Superiority ordered on turn 10 first guards while the computers move after turn 11. A
fighter that fought then has full moves on turn 12.
