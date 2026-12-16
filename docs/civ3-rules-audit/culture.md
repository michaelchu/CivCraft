# Culture evidence

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Two agents read the topic
independently on 2026-12-15 and got the same flip odds. The running game was not observed.

## City flipping (CUL-01 to CUL-06)

`0x4b9850` (the roll), `0x4c5f74` (its call, first step of a city's turn), `0x4c4450`
(immunity), `0x56f6c0` (accept or refuse), `0x570bb0` (transfer). Divisions truncate.

1. A city with immunity above 0 loses 1 and does not roll. Conquest sets it to 1. Founding,
   a flip, propaganda or a treaty sets it to 10. Other nations' cities on the 76 tiles around
   it are raised to at least the same number.
2. The option "Allow Cultural Conversions" must be on, and the city must not be its owner's
   capital. Size, wonders, war or peace, and human or AI do not matter.
3. Each other living nation rolls in turn, lowest number first. The first success takes the
   city. If that nation refuses, the next one still rolls.
4. `x` = its citizens in the city + those of them resisting + (its tiles among the 20 around
   the center − 2, at least 0), at most 10. If 0, there is no chance.
5. Double `x` in disorder. Double it if that nation has more accumulated culture in this city
   than the owner.
6. With 1 added to each national culture: `x × 4` if the rival has more than 4 times the
   owner's, otherwise `x × rival / owner`. This also lowers `x` when the owner leads.
7. Halve `x` on We Love the King Day.
8. Subtract 1 for each land unit with attack or defense above 0. Strength does not matter. An
   loaded Army counts itself and each member. At 0 or less there is no chance.
9. `D = 2000 × distance to the rival's capital / distance to the owner's`, between 500 and
   8000, or 2000 if either has no capital.
10. If the owner's capital was captured since its last roll, `x × 1.4`, for that one roll.
11. The chance is `x / D`. The highest possible is 32%, or 44.8% after losing the capital.

**Worked example.** Size 8 city, 5 citizens and 6 of the 20 tiles are the rival's, national
culture 1,000 against 2,000, 4 garrison units, capitals 12 (owner) and 6 (rival) away.

| Case | Chance per turn | Units for no chance |
| --- | --- | --- |
| Owner leads the city's culture | 1.3% | 17 |
| Rival leads it | 3.1% | 35 |
| After conquest, 4 resisters, rival leads it | 3.5% | 39 |
| Size 1, the owner's citizen, owner leads | 0.3% | 7 |

**On a flip.** A human may accept or refuse a city, and cannot raze it or keep one that leaves.
An AI accepts if it is at war with the owner, a wonder there is useful to it, one of its
citizens lives there, or it has fewer than twice its optimal cities. The owner's units there
are destroyed. The new owner gets one Regular defender: the highest defense it can build there
that has no newer upgrade, then the cheapest (`0x436840`). Culture buildings and
small wonders are lost. Food, shields and production are cleared. Nobody resists.

**Civilopedia.** `GCON_Conversion` lists the same factors without numbers. It also lists
propaganda, which in the program is a separate mission.

**CivCraft.** Missing. It needs, saved: each nation's culture in each city, immunity, and a
lost-capital flag. It also needs a separate transfer path, messages and a warning, the game
option, and AI garrisons that consider the risk.

## Resistance (CUL-07 to CUL-09)

`0x4c26e0` and `0x4b2e20` (start), `0x4b9d90` (end).

Only a conquest starts it. Each foreign citizen rolls once, if its nation still has a city and
is at war with the captor. The chance is the table value plus the BIQ government modifier, −10
to +5. The ratio is captor's national culture to the original nation's.

| Ratio, at least | 300% | 200% | 100% | 75% | 50% | Lower |
| --- | --- | --- | --- | --- | --- | --- |
| Starts | 40 | 50 | 60 | 70 | 80 | 90 |
| Continues | 30 | 40 | 50 | 60 | 70 | 80 |

Each turn every garrison unit, counted as for flipping, tries once. The resister stops unless
the "continues" roll succeeds.

**Conflict.** In the program, peace makes every try succeed but a unit is still needed. The
Civilopedia (`GCON_Resistance`) gives ending the war as enough by itself, and CivCraft does that.
It also says "strong military units", but the program ignores strength.

**Our code.** `crates/civcraft-sim/src/sim/military/resistance.rs`.

## Nationality (CUL-10 to CUL-12)

`0x4b30d0` (assimilation), `0x4c18a0` (population loss), `0x570bb0` (capture).

Each foreign citizen rolls alone every turn if it is not resisting, came with a captured city,
has been foreign longer than not, and the owner's national culture is higher than its nation's.
Chance: Anarchy, Despotism 1%; Monarchy, Republic, Fascism 2%; Feudalism 3%; Communism,
Democracy 4%. Foreign Workers who joined the city never change. The Civilopedia confirms
"longer than not".

**Worked example.** Born on turn 100 and captured on turn 150: the first roll is on turn 201.

**Our code.** `crates/civcraft-sim/src/sim/urban/citizens.rs`, `urban/cities.rs`.

## Culture and borders (CUL-13 to CUL-21)

`0x502450` (building points), `0x4b9600` (per turn), `0x4b7c10` (levels), `0x5e3bb0` (shape),
`0x5e2bf0` (contest).

1. A building doubles at 1,000 years. One built by another nation gives nothing.
2. Mobilization halves each building, rounded up: 1 stays 1, 3 becomes 2.
3. No culture accrues in Anarchy, nor under Fascism in a city with under 51% of its own
   citizens.
4. Levels are at 10, 100, 1,000, 10,000 and 100,000. The Civilopedia gives 20,000 for the
   fifth and outranks the program.
5. A border covers `dx² + dy² ≤` 4, 10, 20, 36, 52, 82 (table at `0x68d5e4`): 9, 21, 37, 61,
   89, 137 tiles. An Ocean tile is only claimed by a city within the first 21. Coast and Sea
   count as land.
6. A contested tile goes to the nearest distance band (the radii above), then city culture,
   older city, national culture, lower number.
7. An unclaimed land, Coast or Sea tile between two tiles of one nation on opposite edges joins
   that nation, repeated until nothing changes (`0x5e36f0`). If two nations qualify, the higher
   national culture wins.
8. Each nation's culture in a city is kept when the city changes hands. A great wonder keeps
   its date and builder, so its builder gets the age bonus back on recapture.
9. A building supplied by a wonder gives its base culture and never doubles. An obsolete
   building gives none, but a great wonder keeps giving its own.

**Our code.** `crates/civcraft-sim/src/sim/urban/culture.rs`, `environment/borders.rs`.

## Capture (CUL-12, CUL-21, CUL-25, CUL-26, CUL-28)

`0x56f6c0` and `0x570bb0`.

1. Culture buildings and small wonders always go. Other buildings each have a 1 in 4 chance, only
   on conquest and only if the captor has no citizens of its nationality there. Great wonders,
   Aqueducts and Hospitals stay.
2. No citizen is lost if the captor has citizens or culture there. Otherwise one is. A size 1
   city is destroyed only if its citizen is the loser's and its culture is under 10.
3. Gold: the loser's treasury ÷ its cities, halved to size 6, × 3/4 to size 12. The last city
   gives everything. With 1,000 gold and 8 cities: 62, 93 or 125.
4. Barbarians do the first that applies: destroy a defense building in a town, take over 10
   stored shields, remove a citizen of the owner's nationality if there are 2, take gold ÷ cities
   (at least 1), take the remaining shields.

## Propaganda (CUL-22, CUL-23)

`0x532290`. Democracies are immune. For each citizen: 30/25/20/10/5/3 by culture ratio, plus the
BIQ value in the **spy's** government row and the target's column, −5 per garrison unit, −40
capital, −20 Courthouse, −10 We Love the King Day, +10 disorder, +20 for the spy's nationality,
between 0 and 95. The city converts at 75% persuaded.

**CivCraft.** Custom espionage is a recorded owner exception. Its government table holds the BIQ
values, but the call in `politics/diplomacy/espionage.rs` passes the target as the attacker. A
Democracy spy against Communism gets −20 instead of +10.

**Not settled.** When the original nation has 0 culture, the resistance ratio divides by zero and
seems to give the highest resistance, which looks like a bug. Also the effect of refusing a city
on relations, and how spy experience levels map to their bonus.
