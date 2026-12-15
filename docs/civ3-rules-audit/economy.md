# Economy evidence

Addresses are for the exe identified in
[`CIV3_EXE_RESEARCH.md`](../CIV3_EXE_RESEARCH.md). Everything here is one reading
of the code by one agent on 2026-12-15. The running game was not observed.

## Corruption and waste (ECO-01 to ECO-10)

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
5. Multiply by the `DIFF` optimal city percentage. The minimum is 1.
6. For this city, add `N/4` for each building with the reduces-corruption flag.
   For shields, add another `N/4` during We Love the King Day.

**Distance**

1. Use the distance to the nearest of the capital and any valid small wonder
   with the reduces-corruption flag. The reference is
   `(map width + map height) / 4`. Width counts both columns, so Standard is 50.
2. By class: Minimal × 3/4, Nuisance and Problematic × 1, Rampant × 3/2. Communal
   uses a quarter of the reference instead.
3. With no trade connection to the capital, × 5/4. Keep the result between 2 and
   the reference.
4. Halve it, rounding up, for We Love the King Day (shields only), and once per
   reducing building. A city holding a center wonder counts as 7 more buildings,
   and the capital as 10.

**Result**

- Rank is the number of the nation's cities closer to the capital than this
  city is to its nearest center. Ties go by founding order. Communal uses half the
  city count for every city. Beyond the optimal number, rank becomes
  `2 × rank − optimal`.
- Loss = output × (rank / (2 × optimal) + distance / reference), rounded.
- Subtract the corruption points of specialists. Apply the `DIFF` corruption
  percentage, which is 100 at every difficulty.
- The cap is `(9 − buildings) / 10` of the output, never below 0.
- Catastrophic loses everything. So do shields in a city in disorder.

**Worked example.** Standard map, Regent (90%), Monarchy, human, not
Commercial, connected, rank 5, distance 10, output 20. Optimal cities are
`(20 + 1) × 90% = 18`. The loss is **7**. With a Courthouse, optimal cities become 23
and distance 5, and the loss is **4**.

**Our code.** `waste_fraction_at` and `map_optimal_city_number` in
`crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`, and
`crates/civcraft-rules/src/rules/native/waste.rs`. `map_optimal_city_number`
compares tile counts with limits from before playable map sizes were halved.
Small, Standard, Large and Huge get 14, 17, 20 and 28. `Civ3WorldSize` already
holds the right values.

**Not settled**

- The human flag (`0xa74eb4`) and difficulty index (`0xa74e7c`) are inferred.
- Whether the Secret Police HQ counts outside Communism was not traced.
- Our map distance formula was not compared with `0x439480`.

## Pollution (ECO-11 to ECO-13)

`0x4b8a10` (citizens), `0x4b8b00` (buildings), `0x4b9f00` (each turn).

- Citizens: size above a `RULE` limit (`0x9e9ae8`, inferred to be the maximum city
  size, 12). With a building flagged to remove it, at most 1.
- Buildings: a stored city total. With a building flagged to reduce it, at most 1.
  How the total is summed was not read.
- Each turn, one tile is polluted if a random number from 0 to 99 is below the
  sum of both: **1% per point**. The 20 tiles around the city are tried in order
  from a random start. The first one belonging to the city and not already polluted
  is chosen.

**Worked example.** Size 15 with 4 building pollution and no reducing buildings
has 7 points, a 7% chance per turn. CivCraft uses 14%.
