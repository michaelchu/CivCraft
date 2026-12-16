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
