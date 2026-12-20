# Government rules

Two independent readings of Conquests, checked against the Civilopedia and
the installed BIQ. The inventory covers voluntary and forced revolutions,
timing and government selection in `politics/government.rs`, tile yields and
celebrations in `finance/economy`, and population losses on government changes.
For upkeep, corruption, war weariness and culture see the economy, combat
and culture audits. AI strategy is a separate area.

## Anarchy duration (GOV-01 to GOV-03)

The Civilopedia (GCON_Strengths, line 631, and GOVT_Anarchy, 7891–95)
describes the Religious advantage without giving an exact duration.
Both readings found the following order.

1. The transition at `0x568efb` installs Anarchy before the call at
   `0x568f09`. Calculate optimal cities as for corruption (`0x573ab0`),
   with the Catastrophic government class and only applicable wonders.
2. The Religious trait returns 2 at `0x544bc2` before any roll or limit.
3. Otherwise add 2 and two separate draws from 0 through 2
   (`0x544bce–0x544c05`). Add the lesser of 3 and the integer quotient of
   three times the city count divided by optimal cities (`0x544c07–0x544c42`).
4. Only computers apply the game difficulty's nonzero DIFF maximum
   (`0x544c35–0x544c6f`). The eight values are 0, 0, 0, 4, 3, 2, 2 and 1.
   A result of 1 goes straight to selection (`0x568f0e–0x568f7f`).
   Longer transitions count down after income (`0x56ce18–0x56ce45`).

On Standard at Regent, without bonuses, 20 × 90% gives 18 optimal cities.
Four cities contribute zero, so the range is 2–6 and the mean is 4.
Twelve cities contribute two, giving 4–8 and a mean of 6. The AI estimate
uses all nine equally weighted pairs, applying the limit before rounding.
The Sid cases distinguish an immediate ordinary transition from two turns
for a Religious civilization. See the anarchy tests in `politics/government/tests.rs`.

## Celebration (GOV-04 and GOV-05)

Civilopedia 1789–1806 and the checks at `0x4c5a40–0x4c5b55` require
size at least six (BIQ RULE), nonnegative food, no resisters or unhappy
citizens, and more happy than content. Three of each fails, four happy
and two content succeeds. The call at `0x4c60f8` precedes waste and growth.
Apply waste relief on that turn, including the first qualifying turn.
The shield calculation at `0x4b82cf` and `0x4b8553` already raises the
local optimal count by one quarter of the map base and halves distance
rounded up. Commerce gets neither benefit.

Republic and Democracy have GOVT commerceBonus. At `0x5e7417–0x5e742b`
a positive tile gains one regardless of celebration. One commerce becomes
two even during a celebration. The previous extra increment came from Freeciv.

## Agricultural food (GOV-06)

The Agricultural bonus in the Civilopedia (600–602) normally precedes
the Despotism or Anarchy tile penalty. Both readings found the exception at
`0x5e69a2–0x5e69e6` for a city tile with fresh water. Map slot 24 in both
tables (`0x68d1d0`, `0x68d86c`) points to `0x603850`, the same fresh-water
test as for growth. A plains center producing three food keeps all three
by a river and gets two on a dry site. Other outputs keep their penalties.

## Forced resettlement (GOV-07)

Civilopedia GOVT_Fascism (8070) states adoption and conquest both cause
population losses. Fascism alone sets GOVT forceResettlement. The adoption
loop at `0x568e15` and transfer at `0x5714c8` call `0x568d70`. The initial
size determines the loss, preserving the last citizen. Sizes 1, 6, 7 and 13
become 1, 5, 5 and 10. The game keeps its existing citizen selection order
because the readings settled the count only.

The check at `0x5714c8` belongs to the shared transfer routine
`0x570bb0`. Trade, propaganda and cultural conversion now all use
`transfer_city_because` for the loss. Conversion has no second deduction.
Conquest uses its separate capture path after the normal capture loss.

## Overthrow (GOV-08 and GOV-09)

After accounting, `0x56ce4c–0x56ce73` tests GOVT war weariness 2
(Democracy) and a result above 90 from `0x50a3b0`. Count all living
contacts, but sum signed points only for wars. With one peaceful contact
and one enemy, 181 divided by 2 truncates to 90 and 182 gives 91. Only the
second starts Anarchy. The Civilopedia (1994–2003, 7891–93) separately allows
prolonged disorder to lead to overthrow. Neither reading established a
definite local threshold, so the existing disorder rule stays pending evidence.

A follow-up trace of 0x568ed0 found AI government selection at 0x446794,
interactive paths at 0x472749, 0x4e516d and 0x4e5496, and the national
check at 0x56ce73. None supplies a city disorder counter threshold. A second
reading agrees: no counter of disorder turns exists. The Civilopedia outranks
the program, so the overthrow stays, on our own third turn.

## The mob (GOV-13)

City turn `0x4c5600`, read twice. A city still in disorder (`0x4c56b3`) rolls
rand(100) < RULE `chanceOfRioting` (20); never the capital; at size 6 or less a
second roll rand(100) < 40 must succeed too. Then up to size + 21 random building
types are tried until one stands that is no wonder or small wonder and does not
allow size 2 or 3 (Aqueduct, Hospital). It is lost. Message:
`CIVIL_DISORDER_INTENSIFIES`. Civilopedia 2001 says the same without numbers.

## Mobilization (GOV-10)

Read twice from the program. Start (`0x4e7750`): Nationalism and no Anarchy; no
war is needed. While mobilized an improvement must have the BLDG
`militaryInstallation` flag, or be Wealth, the United Nations or a spaceship part
(`0x576bd6`). Units are not limited.

Each worked tile that already gives a shield gives one more while the city builds
a unit with an attack that is not a passenger ship (`0x5e6e9b`, gate `0x4c74b0`).
Cannons and bombers have no attack, so they add nothing. The order is the Golden
Age's shield, mobilization's, then the Despotism loss above 2.

Worked example: tiles of 3, 1 and 0 shields and a Knight give 4, 2 and 0, and
under Despotism 3, 2 and 0. A Settler, a Galley and a Cannon leave 3, 1 and 0.

It ends with any peace signed, or when a nation we are at war with is destroyed
(`0x57570c`).

## Draft (GOV-11)

Gate `0x4bbdb0`: besides the size, technology and limit, no disorder, no resister
and at least one citizen of the owner's nationality, who is the one to go
(`0x4bbff0`). The unit (`0x436840`) has the PRTO draft ability and is buildable in
the city: highest defense, then cheapest. With none there is no draft.

The [follow-up](three-passes.md#economy-units-and-map) confirmed that
a newly drafted Conscript starts with full movement, as now implemented.

## Martial law (GOV-12)

`0x4c46b5` skips martial law while any citizen resists. `0x5b4519` counts units
with an attack or a defense, so a Catapult, Cannon or Artillery calms no one.
