# Economy evidence

See the paired review of [Worked tiles, city output and improvement sets](routine-review.md#output-and-control).

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Read on 2026-12-15. The audit
table says which parts had a second, independent reading. The running game was
not observed.

The early worked examples compare against CivCraft at the time of
research. See the [implementation audit](final-audit.md) for current
differences and the [inventory](../CIV3_RULES_AUDIT.md) for build status.

## Corruption and waste (ECO-01 to ECO-10, ECO-19, ECO-20)

`0x4b8140` (one city) and `0x573ab0` (a nation's optimal cities). All divisions
drop the remainder. `N` is the `WSIZ` optimal city number.

**Optimal cities**

1. Start with `N`. Add `N × 3/8` per Forbidden Palace type wonder (`N × 3` under
   the Communal class).
2. Commercial adds `N/4`.
3. By corruption class: Minimal and Nuisance add `N/8`, Problematic `N/16`,
   Rampant nothing, Communal `2N`.
4. A nation not flagged human adds `N/8`, `N/4` or `N/2` at difficulty index 3, 4,
   or 5 and up (Monarch, Emperor, Demigod).
5. Multiply by the `DIFF` optimal city percentage. The minimum is 1. The AI always
   uses the `RULE` default difficulty (Regent, 90%). On a Standard map at Sid, under
   Monarchy, that gives the AI 27 and the human 10.
6. For this city, add `N/4` for each building with the reduces-corruption flag.
   For shields, add another `N/4` during We Love the King Day.

**Distance**

1. Distance is the longer diagonal span plus half the shorter (`0x439480`). Use the
   distance to the nearest of the capital and any valid small wonder with the
   reduces-corruption flag. The reference is
   `(map width + map height) / 4`. Width counts both columns, so Standard is 50.
2. By class: Minimal × 3/4, Nuisance and Problematic × 1, Rampant × 3/2. Communal
   uses a quarter of the reference instead.
3. With no trade connection to the capital, × 5/4. Keep the result between 2 and
   the reference.
4. Halve it, rounding up, for We Love the King Day (shields only), and once per
   reducing building. A city holding a center wonder counts as 7 more buildings,
   and the capital as 10.

**Result**

- Rank is the number of the nation's cities closer to the capital than this one,
  counting the capital (`0x4b8698`). Other centers do not change it. Ties go by
  founding order. Communal uses half the
  city count for every city. Beyond the optimal number, rank becomes
  `2 × rank − optimal`.
- Loss = output × (rank / (2 × optimal) + distance / reference), rounded.
- Subtract the corruption points of specialists. Apply the `DIFF` corruption
  percentage, which is 100 at every difficulty.
- The cap is `(9 − buildings) / 10` of the output, never below 0.
- Catastrophic loses everything. So do shields in a city in disorder. A nation
  without a valid capital loses nothing (`0x4b81b7`).

**Worked example.** Standard map, Regent (90%), Monarchy, human, not
Commercial, connected, rank 5, distance 10, output 20. Optimal cities are
`(20 + 1) × 90% = 18`. The loss is **7**. With a Courthouse, optimal cities become 23
and distance 5, and the loss is **4**.

**Our code.** `crates/civcraft-rules/src/rules/native/waste.rs` (formula) and `city_losses` in
`crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`.

The old discrepancy in distance and connectivity was addressed.
`city_losses` uses `civ3_distance` and `trade_network_joins` for the capital
link. See [TRD-01 to TRD-05](trade.md#links-trd-01-to-05) for the later
network readings. The Secret Police HQ counts only under Communism.

## Pollution (ECO-11 to ECO-13, ECO-21)

`0x4b8a10` (citizens), `0x4b8b00` (buildings), `0x4b9f00` (each turn).

- Citizens: size above a `RULE` limit (`0x9e9ae8`, the maximum city
  size, 12). With a building flagged to remove it, at most 1.
- Buildings: a stored city total. With a building flagged to reduce it, at most 1.
  A building's BLDG pollution is added when built and subtracted when removed
  (`0x4b3f20`).
- Each turn, one tile is polluted if a random number from 0 to 99 is below the
  sum of both: **1% per point**. The 20 tiles around the city are tried in order
  from a random start. The first land tile worked by a citizen of this city is
  chosen. Existing pollution is not checked. If none qualifies, nothing happens.
- There is one roll per city per turn, with no difficulty or AI difference.

**Worked example.** Size 15 with 4 building pollution and no reducing buildings
has 7 points, a 7% chance per turn.

**Our code.** `crates/civcraft-sim/src/sim/environment/pollution.rs`. We step
through the 20 tiles row by row. The original goes round the inner ring, then the
outer one (`0x5f66a0`). The same tiles qualify, with slightly different odds.

**Yield (ECO-49).** Civilopedia `GCON_Craters`: "Like pollution, the presence of
craters reduces a square's production, commerce, and food output by one." The
program disagrees on pollution: with bit 0x40 set a tile gives nothing
(`0x5e6a3d`, `0x5fa0d0`). The Civilopedia outranks it. The loss comes after the
Despotism penalty, never goes below zero, and counts once for each of the two.
Where they share a tile the text gives no total, so taking one for each is our
reading. Example: irrigated grassland giving 4 food makes 3 under Despotism, 2
polluted and 1 with craters as well. Our fallout is Civ III's pollution.

## Rushing (ECO-14, ECO-22 to ECO-26)

`0x4bc2d0` (check and price), `0x4bcd10` (apply), `0x4bc0a0` (AI discount).

1. Refuse in disorder (`0x4bc2fc`), with any resister (`0x4bc341`), for a Great
   Wonder, Small Wonder, Palace, spaceship part or Wealth (`0x576010`), or under a
   government that cannot rush.
2. Gold is missing shields × 4, doubled when no shields are stored.
3. Population is missing shields / 20, rounded up, doubled when no shields are
   stored (`0x4bcaad`). Refuse if it exceeds half the city size, rounded down
   (`0x4bcaf8`).
4. The AI pays price × k / (difficulty index + 3), never more than full price. `k`
   depends on the purpose: short of defenders 2, needed for growth 4, culture 5, a
   trade link for the capital or a city cut off from it 5, happiness 3, attack or defense unit 3, otherwise 3. A unit case
   with 1 (`0x436117`) is not identified, and a case with 4 (`0x43632a`) is probably
   a naval transport.
5. A counter rises by 20 per citizen used and falls by 1 each turn. Unhappy faces
   are the counter / 20, rounded up (`0x4c47c8`). Luxury happiness offsets them one
   for one.

**Worked example.** A 60-shield improvement with nothing stored costs 480 gold or 6
citizens, so the city needs size 12.

**Our code.** `crates/civcraft-sim/src/sim/urban/buildings.rs` and, for
unhappiness, `crates/civcraft-sim/src/sim/military/draft.rs`.

## Research (ECO-15, ECO-27, ECO-28)

`0x576070` (cost), `0x5762f0` (beakers needed), `0x56e370` (turn).

1. `f` is 10 for a human and the `DIFF` cost factor, at most 10, for the AI.
2. `D` is 7 × living nations / 4. `n` is the nations in contact that know the
   technology.
3. `x = (D − n) × TECH cost × f / D`.
4. Cost = map rate × x / (10 × the smaller of the cost factor and 10), at least 1.
5. A turn with no beakers does not count. Otherwise the technology completes when at
   least 4 turns have counted and either the cost is met or 50 turns have counted.
6. Completing or changing the project clears both beakers and turns (`0x56df23`,
   `0x56d9b4`).

**Worked example.** TECH cost 5, Standard map, 8 nations, 3 in contact know it. At
Deity the human pays 156 and the AI 92.

**Our code.** `technology_cost` and `resolve_research_turn` in
`crates/civcraft-sim/src/sim/science/research.rs`. `resolve_research_turn` can
complete several technologies in one turn.

## Food and growth (ECO-16, ECO-29 to ECO-34)

`0x4b8fb0` (growth), `0x572460` (factor), `0x4b7500` (food eaten).

1. Citizens who are not resisting eat 2 each. In disorder the city neither grows nor
   starves.
2. If the store falls below 0, it becomes 0 and one citizen is lost.
3. The box is 2 × factor × 1, 2 or 3 by town, city or metropolis. The factor is 10
   for a human and the `DIFF` cost factor for the AI: a town's box is 40 at
   Chieftain, 20 at Regent, 12 at Deity and 8 at Sid.
4. If growth is blocked, the store stays at exactly a full box. Size 6 needs an
   Aqueduct or fresh water. Size 12 needs a Hospital type building.
5. On growth, the store becomes half the old box with a Granary (`0x4b92f7`) and 0
   without (`0x4b92fc`). Any surplus is lost.
6. The city gains 1 citizen, or 2 with Longevity if not blocked (`0x4b943f`).
   Production runs after growth.

**Worked example.** Size 6 with an Aqueduct, 18 stored and +5 food. It reaches
size 7 with 0 stored, or 10 with a Granary.

7. Fresh water (`0x603850`) is a river along an edge of the city's own tile or through one of its
   corners, or a lake on or beside it: at most 20 water tiles joined across edges.
8. A city that shrinks into a smaller class keeps at most half the new box with a Granary and
   nothing without. A captured city's food is 0.

**Our code.** `crates/civcraft-sim/src/sim/urban/cities/growth.rs` and
`crates/civcraft-rules/src/world/fresh_water.rs`.

## Upkeep (ECO-17, ECO-35 to ECO-39)

`0x5693a0` (units), `0x5690c0` (exempt units), `0x569040` and `0x4b3dd0`
(buildings), `0x56ca88` to `0x56cdf4` (payment).

- Units cost (all units − exempt units − free units) × the government's price. Units
  of another nationality and kings are exempt. A nation without cities pays nothing.
- A flat free unit value of −1 makes all units free. Only Anarchy has it.
- Buildings cost their BIQ maintenance. Free: all of them in Anarchy, obsolete ones,
  those an active wonder also grants, and trade buildings under Smith's.
- Payment takes buildings first 75% of the time and units first otherwise. If
  either bill cannot be paid, gold becomes 0 and one building is sold or one unit
  disbanded. Both can happen in one turn. A human on Chieftain loses only gold.
- The building is random, but never a wonder, Palace, Aqueduct or Hospital. The unit
  has the highest expendability score (`0x447530`).

**Worked example.** Human Republic, city sizes 3, 4, 6, 8, 12 and 14, 20 units of
which 2 are captured Workers. 13 are free, so the cost is (20 − 2 − 13) × 2 = 10.
In Anarchy the cost is 0.

**Our code.** `crates/civcraft-sim/src/sim/unit/upkeep.rs`,
`crates/civcraft-sim/src/sim/unit/disband_choice.rs` and
`crates/civcraft-sim/src/sim/finance/economy.rs`. The score leaves out or approximates
a few terms, marked there.

## Specialists (ECO-18, ECO-40 to ECO-46)

`0x4b7770` (commerce), `0x4c4660` and `0x4c5130` (mood), `0x4b88fd` (Policeman),
`0x4c0fb0` (Civil Engineer), `0x4c24f0` (default type).

- Entertainer, Scientist and Tax Collector points are added after corruption, the
  slider split and building multipliers. CivCraft applies the Civilopedia’s 25% Age of Science bonus. See the [credit trace](coverage-review.md#research-and-anarchy).
- Content citizens from the difficulty are counted among workers only.
- A Policeman takes 1 off commerce loss and 1 off shield loss, before the cap.
- A Civil Engineer adds 2 to a separate store while the city builds an improvement
  or wonder. It has no waste and no Factory bonus.
- The only requirement is the technology: Nationalism for the Policeman, Replaceable
  Parts for the Civil Engineer. There is no minimum city size.

**Worked example.** Two Scientists in a city with +100% science add 6 beakers.
CivCraft adds 6 after the multiplier.

**Our code.** `crates/civcraft-sim/src/sim/finance/economy.rs`, `city_mood.rs`,
`worker_assignment.rs` and `ruleset.rs` in its `economy` folder, and `City::specialist_commerce` in `economy.rs`.

**Disorder (ECO-46).** Two readings found no disorder check on gold or science in the
program. The Civilopedia (`GCON_Disorder`) says no revenue comes in from commerce.
It outranks the program, so our rule stays.

## Happiness order (ECO-48, ECO-51)

`0x4c4660`, applied at `0x4c4828`. Three readings agree.

1. Working citizens are born content up to the difficulty's number, the rest unhappy.
2. **Content total:** buildings, wonders and military police.
3. **Happy total:** luxury tax, entertainers, luxuries (with a Marketplace 1, 2, 4, 6, 9, 12, 16, 20)
   and war happiness, less anger from the draft, rushing and propaganda, war weariness, and 1 per
   citizen of an enemy nation.
4. If one total is negative and the other positive, they cancel one for one.
5. Content faces turn unhappy citizens content. Happy faces then turn content citizens happy at 1
   each and unhappy ones happy at 2 each. Negative totals do the reverse.

**Worked example.** Regent, Republic at peace, size 12, Temple and Cathedral, 3 luxuries with a
Marketplace, 2 luxury tax, one draft: 5 happy, 1 content, 6 unhappy. CivCraft gives 4, 3 and 5.

**Our code.** `crates/civcraft-sim/src/sim/finance/economy/city_mood.rs`.

## Roads on city tiles (ECO-50)

[Paired checks](coverage-review.md#city-and-combat-checks) confirm that
founding and transfer add roads on terrain with a road bonus. The rail
job prerequisite controls automatic rail. CivCraft uses `lay_city_road`.
The original setter adds flags, leaving an open question about previously
railed centres acquired before Steam Power.

## Draft and rush anger (ECO-57)

Involuntary transfer halves the timers separately toward zero unless
both parties are human. See [the transfer conditions and example](coverage-review.md#city-and-combat-checks).

## Rushing twice (ECO-58)

`0x4bc2d0` (check), `0x4bcd10` (payment). Neither the founding turn nor an earlier rush in the same
turn is refused, for a human or a computer. Rushing sets city status bit `0x10` until the item is
finished. Its only reader (`0x4c7818`) stops a switch to a wonder, the Palace or a spaceship part.

**Worked example.** In its founding turn a city rushes a 10-shield Warrior for 80 gold, switches to a
60-shield improvement and rushes that for 200. A third press finds nothing left to pay.

## Switching production (ECO-59 to ECO-61)

`0x4b6a70` (switch), `0x4b6590` (`CONFIRMSWITCH`), `0x4c7810` (refusal), `0x4bc030` (who may take
forest and disbanding shields). Two readings agree.

1. New stock = the smaller of the stored shields and the new item's cost for that player, at least 1.
   The kind of item is never compared. Switching back restores nothing.
2. Wealth costs 1, so at most 1 shield stays, and the next turn sets it to 0.
3. Finishing an item empties the box (`0x4c0378`, `0x4c0cce`). A turn's income stops at the cost.
4. Shields from a cleared forest, a disbanded unit, a rush or a Leader stop at the
   item's cost and mark the city until a unit or building is finished. While marked, with more than
   1 shield stored, it cannot switch to a wonder, the Palace or a spaceship part.
5. A city building one of those, or Wealth, takes nothing from forest or disbanding.
6. The Civil Engineers' store is separate and is not cut.
7. With Recycling, a sale credits a quarter of the building cost up to the same cap
   (Civilopedia `TECH_Recycling`). Neither voluntary sale at `0x4b43ba` nor upkeep sale
   at `0x4c8ca6` sets the mark. The write at `0x4ba586` is on a different path.

**Worked example.** With 90 shields in the Pyramids: a Cathedral (160) keeps 90, a unit of 30 keeps
30, and switching back to the Pyramids then starts from 30. Wealth keeps 1.
