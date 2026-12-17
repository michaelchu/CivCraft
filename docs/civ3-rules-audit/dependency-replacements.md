# Campaign dependency replacements

Two independent static readings used C3X names and the Steam address column
against the local Conquests executable with SHA-256
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
The findings below describe stock behavior. The project choices identify
where CivCraft supplies its own policy.

## Random streams and maps

Both readings traced the state update at 0x6263f0 and bounded draw at
0x626440. The next word is the low 32 bits of 1103515245 times the old
word plus 12345. Bits 16 through 30 give a sample out of 32768. The
bounded result truncates the sample times the low 16 bits of the bound
divided by 32768. Combat at 0x4ab206 and 0x4ac7dc and bombardment at
0x4a9163 use 1024. Seed 1 gives 526, 179, 316, 547 and 970 at that bound.

CivCraft keeps a deterministic folded seed, skips trivial choices and uses
three samples for choices above 65535. Stock advances even for bounds zero
and one. Stock can reseed from the clock at 0x59f186. Initial seed provenance
and complete draw order are unresolved. A shared seed cannot reproduce a
stock campaign. Goal-free research uses one index in the available advances
for new campaigns. Older streams retain the previous sampling order.

Both readings found a separate map resource stream at 0x602131–151 seeded
by (map seed + 98531) times a secondary factor and a forward shuffle at
0x60217d–1bd. Genesis uses its own SplitMix64 stream, a forward shuffle
of eligible sites, direct uniform resource choice and a village budget with
three-step spacing. The coastline uses two scales of wrapped geology noise.
The separate Conquests map generator keeps its own placement algorithm.

## Citizen assignments

Both readings found the governor through 0x68ad94 and 0x437000, with
raw tile yields at 0x4b72f0 and scoring at 0x42d1e0–384. Subtract the
outgoing worker's food from the city balance when evaluating a replacement.
Target two surplus food when growth is possible and zero otherwise.
Each food up to the shortfall earns 16. Extra food earns 4, or 16 with
food emphasis, and zero when growth is blocked. During a shortfall shields
earn 4 and commerce 1. Otherwise shields earn 16 and commerce 1, quadrupled
by their respective emphases. Finished orders suppress shields. Catastrophic
corruption suppresses both shields and commerce. At net food +1 with
growth available, no emphasis and production outstanding, a 2/1/1 tile
scores 16 + 4 + 4 + 1 = 25.

The fill scan at 0x4371c8–2ae keeps the first highest positive score.
Stock also compares replacements at 0x43730b–539. CivCraft uses stable
campaign radius order and maps the saved weight presets to emphases.
It then evaluates individual reassignments using actual mood, taxes,
specialists and custom minima. This is a bounded local search. It can
miss feasible arrangements requiring simultaneous changes. Stock mood
and specialist selection remain unresolved. Military police read GOVT
limits directly and stop during resistance at 0x4c46b5.

## Routes, guards and danger

Both readings found 0x58d270 calling 0x58c080 for edge costs, rejecting
negative steps, refilling exhausted movement at 0x58d81e–84e and replacing
strictly cheaper routes at 0x58da65. See [route evidence](routes-prices-and-timers.md)
for direction order and ties. CivCraft uses a stable priority queue,
retains the risk penalty for cautious routes and still excludes unsafe
water throughout ordinary routes. Fuel states and transport permissions
remain separate policy areas.

Both readings agreed on the escort target at 0x44c930 and co-located
count at 0x44cde0. The existing escort implementation supplies both.
Individual fight estimates at 0x4adf40 account for defensive fire.
See [later readings](later-readings.md). The destination check requests
protection against a spotted attacker with at least 512 chances in 1024
or an exposed civilian. Travel discounts, rescue priorities and citywide
pressure are CivCraft decisions. Garrison defenders contribute individually.
Attacker matchups already include the city's defense bonus.

## Action conditions and effect tables

This pass takes the compiled tables from 51 enablers for 37 actions to
38 for 28, and from 94 effect rows to 67. The generic identifiers are
internal to this build. No compatibility names were added for removed
actions, conditions or effects.

### Movement evidence

Two independent readers traced the Steam executable identified above,
using C3X names to locate the stock functions.

- The first followed the Army ability check in `Unit_get_max_move_points`
  (0x5cd030) and the ordinary call at 0x5cd168. At 0x5dceb9–d2 the
  non-sea return follows the multiplication by the road rate.
- The second followed 0x5cd041 to 0x5cd14f and the call to 0x5dceb0.
  PRTO movement at +0x70 supplies the base. Only Sea at +0x9c reaches
  the additional bonus code.

The campaign's Tactical Nuke and ICBM are land units with one move.
At a road rate of three, either gets three fragments even with both
Advanced Flight and Rocketry. The former +8 rows for each advance are
gone. This reading does not establish missile range or launch eligibility.

### Systems with their own rules

- [Airlifts](movement.md) use PRTO airlift capability, positive moves,
  cargo checks, Airport or Airfield ownership and the departure-use flag.
  C3X locates the source and destination checks at 0x5d3c40 and 0x5d2090.
- [Map knowledge](later-readings.md) checks Satellites directly for the
  stock TECH flag 0x400000 at 0x56e1c7. Knowledge and live sight stay separate.
- [Specialists](economy.md) contribute three science, two gold or one
  luxury after multipliers (0x4b7770). Forecasts and governor candidates
  share the calculation. GOVT militaryPoliceLimit controls military police.
- [Nuclear interception and upgrades](units.md) already have dedicated
  simulation code. SDI makes one roll for the first eligible victim.
  Leonardo's Workshop affects the quoted upgrade price.
- CivCraft excludes the barbarian seat from meetings directly. Its AI
  estimates empire happiness benefits from unhappy citizens and entertainers
  in eligible cities. The valuation is a project choice. No stock formula
  for this valuation was established.

## Combat and capture

This pass removes nine enablers for six actions and four effects. The
remaining tables contain 29 enablers for 22 actions and 63 effects.
Attack, city entry, capture and bombardment eligibility now use simulation
rules directly. Fortification and building defense still use effects.

### Evidence from the stock Steam executable identified above

C3X supplied function names. Two independent static readings followed
the stock branches. No C3X gameplay patches were adopted.

1. At 0x5c7a40, Unit_move_to_adjacent_tile detects foreign units and calls
   0x5c4b40 at 0x5c7d72. That path calls 0x5c75a0, which calls
   Unit_do_capture_units (0x5c5670) at 0x5c779a or 0x5c7851. Result 2
   rejoins movement at 0x5c7da4, charges movement at 0x5c7f3d and reaches
   Unit_move at 0x5c886d. No separate adjacent transfer was found.
2. The second reading followed result 2 through Trade_Net_get_move_cost
   at 0x5c7ede. For ordinary costs, 0x5c7eed jumps to 0x5c7f08. The
   comparison at 0x5c7f16 applies a one-point floor to the step cost,
   even for fast units. Result 3 instead spends one point and stops at
   0x5c7d91. The exact conditions around 0x5c783e remain unresolved.
   CivCraft's shortcut rejects blocked entries without attempting that
   special outcome.

For population, the first reading found no removal in Fighter_fight
(0x4ac060) or its kill scoring paths at 0x4ad053 and 0x4adb60.
Collateral damage at 0x4ac8ce passes kind 1 through 0x4a91b9 to the
building branch at 0x4a92bd. The second reading traced defender removal
at 0x4ad099 and located the fighter's population call at 0x4a963a in
the kind 0 bombardment branch. Conquest has separate paths at 0x56f8db
and 0x570623. This supports removing the automatic melee casualty.

### Gameplay changes and deferred retests

| Area | Expected behavior and checks |
| --- | --- |
| Capture | The shortcut now moves the captor onto the tile. Previously it transferred units from a distance for six fragments. Compare direct movement and the shortcut on roads (two fragments become six) and hills (twelve fragments), including partial moves, pathfinding and UI availability. |
| Stacks | One eligible target used to expose the entire stack. Verify defended stacks, neutral bystanders, cities and nonadjacent targets reject the shortcut. Check Settler conversion to two Workers, nationality, artillery buildability, Leader destruction on entry, barbarians and war weariness. |
| Melee | Killing the first of two defenders in a size-four city should leave four citizens with or without walls. Verify the second defender blocks entry, final-point victories permit entry, walls still defend and bombardment can reduce population to one. Check empty and loaded Armies, Blitz, Marines and volcano footing. |
| Movement after victory | Charge only the extra terrain cost above the attack point. A blocked advance must never restore movement. Check retreats and costly terrain. |
| Randomness | Removing the unused occupation draw changes later seeded outcomes after victories and retreats. Check combat round, enslavement and promotion draws, then review seeded AI games. This cleanup does not establish stock random sequence parity. |
| Bombardment | Capture availability no longer suppresses an otherwise legal bombardment. Verify target selection and damage where both actions are possible. |

The regression fixtures were edited for later execution. Start with
movement, combat, veterancy, armies, cities, aviation, diplomatic contact
and war weariness. No gameplay tests were run in this pass.

## Transport, worker jobs and defense

This pass removes 18 enablers for 15 actions and eight defense effects.
The remaining 11 enablers cover seven nuclear, paradrop, movement and
veterancy actions. At that stage 55 effects remained. The simulation still
uses typed action IDs for direct queries. Two disembark variants are gone.

### Evidence

The executable is the stock Steam build identified above. C3X labels
guided static checks against the disassembly. This pass uses the existing
paired reviews for executable findings and introduces no new rule based
solely on one reading.

- [Transport and Armies](leaders.md) covers Unit_can_load at 0x5d4970.
  The self check at 0x5d497a precedes calls to 0x439ac0 and 0x5cd600
  at 0x5d4982–0x5d49a3. An Army of two needs three free berths. The
  simulation uses PRTO capacity and cargo capabilities, ownership, free
  slots and the actual parent chain. Removing the reciprocal type veto
  is a CivCraft choice. The roster regression checks for reciprocal pairs.
- [Worker orders](workers.md) covers TFRM points, TERR cost and worker
  rates. Leader_can_do_worker_job at 0x56b030 calls the water check
  at 0x56b2e4 and resource check at 0x56b69d. Civilopedia lines
  8147–8155, 8186–8199 and 8240–8243 cover irrigation, barricades,
  railroads and planting. Grassland takes 18 planting points at cost
  one, or nine turns for a normal native Worker. CivCraft treats bonus
  grassland as grassland and remembers its shield when planting.
- [Combat](combat.md) covers 0x579700, 0x579830 and the building
  comparison in City_get_building_defense_bonus at 0x4c86a0.
  The RULE population thresholds and BLDG defense values give a
  size-six town with both Walls and Civil Defense 50%, a size-seven
  city 100% and a size-thirteen metropolis 150% before terrain and
  unit modifiers. The Great Wall grants Walls on its own continent.
  SAM and coastal defenses keep their separate combat paths.

### Gameplay changes and deferred retests

| Area | Difference or invariant | Retest |
| --- | --- | --- |
| Boarding | An empty tile could pass a relationship check. Board and embark now require a compatible carrier with room. Actual loading already required one. | Empty, foreign and full carriers, carrier refueling, tactical missiles, Helicopters, nested Armies, unload all and cycle rejection. |
| Landing | Ordinary movement now handles disembarkation directly. Both former alternatives together accepted either kind of footing. No intended change to legal moves. | Land with zero or one fragment, reject open sea without a ship, check transfers, Army members, amphibious attacks and AI paths. |
| Irrigation | A remote preview uses the work site instead of the Worker's position. This can change AI job choices. | Dry origin with wet destination and the reverse, projected irrigation, Electricity, lakes, rivers and water through cities. |
| Forests | Bonus grassland used a 15-turn fallback. It now takes nine turns and clearing restores the bonus, including after saving. Planting remains unavailable on tundra. | Plant and clear on Plains and both grasslands. Check save round trip, one-time forest credit, Marsh and Jungle clearing. |
| Other jobs | Placement, timing and mine/irrigation replacement now use direct checks. No intended change to normal work rates. | Iron and Coal with Steam Power, projected roads, fort upgrades, consumed Workers, damage priority, pillage and pooled labor. |
| Defense | No intended change to combat percentages. The advisor evaluates the actual gain from construction, so redundant protection and cities in resistance can change production advice. | Sizes 6, 7, 12 and 13, resistance, Walls plus Civil Defense, Great Wall continent and obsolescence, Fortress 50%, Barricade 100%, fortification 25%, bombardment and threat estimates. |

Start with the action rules, movement, terrain work, save, bases, aviation,
normal paths, advisor defense and engine rules fixtures. Compilation checks
do not establish gameplay parity. No tests were executed in this pass.

## Final action table removal

The last 11 enablers covered seven actions. The table, its index, the
actor and target evaluator and all seven identifiers are gone. Shared
condition constructors remained for effects and terrain. The action pass left the 55 effect rows unchanged. Worker, fortification and transport orders still have typed
identifiers for their direct simulation checks.

### Evidence and gameplay impact

Static checks used the Steam image identified above, C3X names and the
previous paired readings linked below. No C3X patches were adopted.

- **Nuclear weapons.** The [paired nuclear review](units.md#nine-tile-event)
  covers SDI at 0x5c2697 and 0x5c2978 and casualties through the despawn
  call at 0x5c3199. It does not settle all launch restrictions. CivCraft
  retains known tiles, remembered ownership, war and movement for remote
  strikes, the mixed-stack exclusion and the in-place exception. An
  exhausted weapon can still detonate at its origin. ICBMs retain global
  range. Empty enemy territory remains targetable. The three event strings
  are unchanged. No blast or interception changes are intended.
- **Paradrops.** [MOV-10](movement.md#airlifts-and-paradrops-mov-08-mov-09-mov-10)
  and Civilopedia lines 2999–3001 cover launch sites. Unit_can_airdrop
  reads movement spent at 0x5d00df and 0x5d0185. The Airport call is at
  0x5d00ed. Landing consumes the allowance at 0x5d0498. Both campaign
  paratroopers have one PRTO move, currently six fragments. The fixed
  six-fragment floor is gone. An unspent unit can still drop after free
  rail travel, while a unit with five fragments cannot. A smaller custom
  allowance would now suffice if completely unspent. The existing peaceful
  foreign launch-site restriction remains provisional. Helicopter cargo
  and landing resolution are unchanged.
- **Regular movement.** Unit_move_to_adjacent_tile at 0x5c7a40 charges
  movement at 0x5c7f3d. The simulation already checks remaining movement,
  carrier links, work, sentry status, treaties, terrain and defenders.
  Removing the duplicate action query should leave destinations and costs
  unchanged. One fragment permits a final ordinary step. Zero blocks it.
- **Veterancy.** [COM-19–36](combat.md#retreat-promotion-healing-com-19-to-com-36)
  covers promotion at 0x5cdb10 and the guaranteed second win. Civilopedia
  lines 1446–1472 and the native experience catalog define the ranks.
  Promotion and Great Leader checks now use the unit's native level count.
  The discarded adapter always multiplied strength by 100%. Rank still
  changes hit points. A normal Regular retains a one-in-four promotion
  chance against a non-barbarian without the Militaristic trait.

### Deferred regression checks

| Area | Cases |
| --- | --- |
| Nuclear | Run nuclear launch, remembered city, scenario, war weariness and SDI fixtures. Compare AI and human ICBM range, tactical limits, peace, exhausted launches, mixed stacks, weapon removal and event labels. |
| Paradrop | Check both unit types, Airports, Airfields, peaceful foreign origins, partial movement, free rail, range, repeated drops, hidden occupants and water loss. |
| Movement | Check partial and zero movement, broken carrier links, disembarkation, sentries, worker orders, roads and rails. |
| Promotion | Compare random state for Workers, Armies and Elite units. Check failed rolls, second victories, turn reset, rank hit points and leader eligibility before promotion. |

No gameplay tests were executed. Remaining work includes generic effects,
terrain and government rules, AI scoring and unresolved targeting policies.
Removing the action evaluator alone does not settle provenance elsewhere.

## City modifiers

All 55 remaining rows, the effect identifiers, index, loader and evaluator
were removed. Terrain extras still use shared requirement predicates.
This change does not establish independent provenance for the entire engine.

### Evidence and gameplay differences

C3X identifies Steam `City_recompute_commerce` at `0x4b7770`. The two local
specialist reviews (`audit/specialists` and `audit2/specialists`) agree on
the order. After corruption the sliders divide commerce at
`0x4b77ec–0x4b782f`. Building flags determine the multipliers at
`0x4b78b0–0x4b7967`. Specialists contribute separately at
`0x4b79b7–0x4b7a34`. The Conquests BLDG records distinguish tax,
research and luxury output. No stock building sets the luxury output bit.
C3X supplied names only.

- The Palace and Forbidden Palace lose their extra 75% tax in Despotism
  and 50% in Monarchy. Capital and corruption mechanics remain in place.
  Early treasuries may run short sooner. Sonata uses the same tax values.
- Marketplace, Bank and Stock Exchange each add 50% of base tax. With
  four commerce split evenly between tax and luxury, the three together
  yield five gold and two luxury, previously five of each. Check disorder,
  AI spending and construction choices. Marketplace happiness from connected
  resources remains separate.
- Anarchy loses the separate 50% luxury cut. This matters only when
  commerce survives to the slider split. Research still stops, building
  maintenance is waived and specialist outputs remain separate.

### Retest later

- Compare live and cached splits for 15 net commerce at 60% science and
  10% luxury with Library, University, Marketplace, two Scientists, one
  Tax Collector and one Entertainer. Expect 24 science, 8 gold and 3 luxury.
- Check Republic and Democracy on zero and positive commerce, Despotism
  and Anarchy above two output, Golden Ages, mobilization, pollution,
  Harbor, Offshore Platform, Commercial Dock and obsolete Colossus.
- Check Oracle with real and granted Temples, Hanging Gardens at home and
  overseas, Internet with an existing Lab, and Hoover with real plants.
  Keep the existing SETI and Iron Works decisions.
- Provisional campaign behavior remains for Republic and Democracy after
  more than two disorder turns, implicit irrigation on eligible unmined
  centers, and extra irrigated river desert food including Flood Plains
  except Oasis. Verify each separately before claiming stock parity.

## Regression review of the conversion

Compared the working tree with an isolated archive of commit `08bdb729`
and a second copy of the working tree restoring just the former Palace,
tax-building and Anarchy commerce modifiers, including Sonata's estimates.
The archive includes the old map, RNG, governor and combat code. It is
not a snapshot taken immediately before deleting the 55 rows. The commerce
control isolates those three policies only.

### Source checks

- The fixture extractor's `--check` matched the installed Conquests BIQ.
  The installed Civilopedia describes the Palace at lines 4261–4265 and
  Forbidden Palace at 5677–5680 as corruption centers. Neither has BLDG
  tax bit 4. See also [Conquests corruption experiments](https://civfanatics.com/civ3/strategy/game-mechanics/everything-about-corruption-c3c-edition/).
- Civilopedia lines 4324–4328, 4402–4405 and 4749–4753 give tax increases.
  C3X labels output flags 0x08 for luxury and 0x10 for tax separately from
  0x400 for luxury trade. The [multiplier worked examples](https://civfanatics.com/civ3/strategy/empire-management/multiplier-buildings-a-practical-primer/)
  also separate the tax share and luxury resources. I found no support for
  retaining the extra palace or luxury multipliers.
- [Anarchy](https://civfanatics.com/civ3/civilopedia/governments/) has
  catastrophic corruption. In CivCraft a capital causes the full loss
  before the slider calculation. Without a capital, the early return in
  `city_losses` bypasses that loss. With eight gross commerce, a 50% luxury
  rate and one Entertainer the expected luxury is one with a capital and
  five without. The latter was three. No separate 50% cut appeared in
  the commerce evidence. The capital-less case is a simulation regression
  check, not a confirmed stock game observation.
- Seed 42 now assigns Carthage to seat 1. Civilopedia lines 9242–9245 and
  [the Civ III FAQ](https://civfanatics.com/civ3/faq/) confirm the Numidian
  Mercenary replacement and Seafaring trait. Tests explicitly requiring
  ordinary Spearmen or neutral center yields now choose a suitable nation.
- C3X labels the governor at 0x68ad94. The [city management overview](https://civfanatics.com/civ3/infocenter/)
  describes mood management. Neither establishes that failing to find a
  calm assignment is correct. Likewise [reports of the submarine bug](https://forums.civfanatics.com/threads/civ3-conquests-additions-changes-list.104294/page-2)
  do not justify a disagreement between pathfinding and attack execution.
  Keep these failures open pending a specific stock reproduction.

### Sixty-turn comparisons

Used the default tiny Genesis world with `headless_sim --seed N --turns 60`,
the default AI and city, civilization and research snapshots. Each current
run reproduced its final save byte for byte. No simulator findings were
reported in these runs. These are samples, not a balance estimate.

| Seed | Last commit cities | Old commerce control cities | Current cities | Current vs control |
| --- | ---: | ---: | ---: | --- |
| 33 | 15 | 13 | 12 | Carthage reported 2 science instead of 4 on turn 1 |
| 42 | 18 | 16 | 17 | Scandinavia reported 2 science instead of 4 on turn 1 |
| 99 | 15 | 22 | 22 | Identical final saves |

The first mismatching event for 33 and 42 was a funding decision. The
rates in both builds went from 60/40/0 to 100/0/0. This demonstrates a
downstream difference even with the same slider choice. It does not
establish a direct change in the research multiplier or prove which AI
assignment is correct. The last commit also selected different opponents
for seeds 42 and 99. Its city counts cannot isolate the economy.

### Test interpretation

The tax valuation test now scores only tax revenue. The report reader
fixture runs for 20 turns because ten produced no shared records and 20
produced one. The assertion still requires a real shared record. The
occupation and goal-free research tests now check the draw contracts
described above. The nuclear trace name is supplied by the military
module to keep the event layer independent of targeting.

The archived commit passed 3,060 all-target tests with nine ignored.
The initial conversion passed 3,017 with 29 failures and nine ignored.
Both documentation tests passed. Test inventories differ. Every remaining
failure also occurred in the old commerce control, which preceded the
fixture corrections. Restoring those three modifiers alone therefore
does not clear any of these failures. Other changes in the conversion
remain possible causes. No failing expectation below was waived.

| Initial failures | Count | What to investigate |
| --- | ---: | --- |
| Desktop | 3 | Hurry eligibility, queued moves, Ivory next to the starting Worker |
| Maps and scripted seats | 4 | Map fingerprint, archipelago quality, expansion and imagined turns |
| Military planning | 9 | Threat arrivals, wall scaling, attack odds, guards, transport landing and sea hunting |
| Movement and air combat | 6 | Submarine visibility and path legality, bombardment, interception and refueling |
| City management | 4 | Preventable disorder, reassignment, fastest growth and the brute-force optimum |
| Other | 3 | Resistance and rushing, unsolicited offers and resource depletion timing |

The simulator findings did not cover these assertions. Treat the conversion
as unverified for release until each failure has a demonstrated cause.

### December 17 follow-up on the 29 failures

The offline workspace run with all targets passed 3,046 tests, with nine
ignored. Both doc tests passed. The separate Genesis sweep below still
shows differences. A passing suite does not establish identical play.

#### Gameplay changes

- An ordinary city stuck in disorder now tries an all-Entertainer starting
  point for movable citizens before improving individual jobs. This can
  change food, production and the timing of growth. C3X identifies
  City_manage_by_governor at Steam 0x68ad94. The score and assignment
  loops at 0x42d1e0 and 0x4371c8–0x43730b support the food and production
  priorities above. The recovery search is our own. The population test
  checks a productive Coal hill, then grass plus hill, then hill again.
  The hurry dialog starts in a calm city. The separate
  [resistance restriction](https://civfanatics.com/civ3/strategy/game-mechanics/the-inner-workings-of-resistance-revealed/)
  remains covered.
- Explicit weighted governor orders now compare distinct yield totals and
  specialist combinations. Fast growth reserves enough food for the
  earliest reachable turn. The independent exhaustive check now tests
  whether all available workers together can produce a surplus. These
  are CivCraft objectives. No stock evidence establishes this optimizer.
- The AI now applies its existing war-plan restriction when initiating
  alliances, protection or passage. The same attitude of +20 is tested
  with and without a plan. The [attitude study](https://civfanatics.com/civ3/strategy/game-mechanics/ai-attitude-study/)
  and [reputation guide](https://civfanatics.com/civ3/strategy/game-mechanics/trading-reputation/)
  distinguish attitude from deal history. Neither verifies this specific
  CivCraft proposal policy.

#### Combat, movement and scenario corrections

- C3X identifies Fighter_roll_for_bombard, Fighter_damage_city_by_bombardment
  and rand_bombard_target at 0x4a90a0, 0x4a9290 and 0x4aab40. The calls
  at 0x4a9163 and in the target selector use 0x626440. Tests use the
  current random stream and check shots and damage on a surviving target.
  The [Conquests FAQ](https://civfanatics.com/civ3/faq/) describes lethal
  bombardment and fighter interception. Artillery now has a visible target
  on its own landmass. The interception fixture retains a fighter for
  the subsequent refueling check.
- C3X maps adjacent movement checks and execution to 0x5c4620 and
  0x5c7a40. The contact paths at 0x5c7f3d and 0x5d00df–0x5d0498 and
  the submarine reports above warrant separate tests for advance knowledge
  and physical contact. A hidden sub is no known pathfinding target.
  Similarly the threat forecast counts a visible ship without reading
  private cargo. Known landing times are checked separately. Those
  information limits are CivCraft policy.
- The military fixtures isolate ordinary naval speed from Seafaring
  (Civilopedia lines 640–643), set the attacker's nation, exercise both
  sides of the garrison threshold, and check defense without a generic
  wall multiplier in an unthreatened city. These scoring thresholds
  describe the local AI. The depletion test observes the announcement
  because replacement can reuse the tile (0x5e5282).

#### Map-dependent coverage and remaining differences

- Desktop tests use an unobstructed route with surviving players and
  seed 47 for adjacent Ivory. The Conquests checksum still matches when
  given the former map number 1750943380 directly. Game seed 42 now
  selects map 42.
- In 100 turns the scripted seat peaked at two cities on 42 and one on
  99, with no comparison on 99. The expansion test uses 7 (peak four)
  and comparison tests use 42, 7 and 33. The old outcomes remain changed.
  These tests check capabilities on selected openings, not overall AI strength.
- The Genesis smoke sample doubled from three to six default worlds per
  preset with unchanged tolerances. On the original three, Small Archipelago
  river frequency and Standard Archipelago and Large Pangaea contrast
  exceeded tolerance. On the separate 495-world sweep, Large Archipelago
  ruggedness was 13.53% vs 12.02% (limit 1.5 percentage points), and Huge
  Pangaea uniformity was 15.68% vs 13.28% (limit 2 points). Both remain
  open. The full sweep retains its original seeds, baselines and limits.
  Genesis is a custom generator with no stock target for these statistics.

### Genesis and scripted opening follow-up

The same 495 worlds now pass all five measures for all 15 presets. The
six-world smoke sample per preset also passes. No reference mean, tolerance,
seed or sample count changed in this follow-up.

| Measure | Reference | Before | After | Allowed absolute difference |
| --- | ---: | ---: | ---: | ---: |
| Large Archipelago hills and mountains | 12.02% | 13.53% | 13.45% | 1.50 points |
| Huge Pangaea uniform regions | 13.28% | 15.68% | 15.25% | 2.00 points |

Genesis now discounts marginal hills with multiple water neighbors.
Regional soil retention has less influence relative to local drainage,
and broad plains allow more meadow patches. Compact maps taper the new
hill and meadow adjustments. Applying them everywhere changed the Tiny
Ivory opening and Sonata expansion. The two revised means are still near
their limits. This is calibration on the existing panel, with no guarantee
that another panel will match or that individual maps stay identical.

The original scripted openings are back in the tests alongside the newer
ones. On 42 the capital repeatedly lost population before producing its
first Settler. Building a guard first allowed earlier expansion. On 99
the desert capital worked Coast. Mining the center reduced food from
three to two and left the store at four. Skipping the mine alone allowed
size two, where the city stalled again. The scripted Worker now avoids
mining city centers. Before founding on a zero-food tile the first Settler
checks for a known legal site with food within two travel turns. It falls
back to the ordinary founding decision when none is reachable.

Across 100 turns seeds 42, 7 and 99 each reached at least three cities
and survived. Seeds 42, 7, 99 and 33 each compared sites in one turn.
These changes affect the scripted opponent only. The classic and Sonata
decision rules were left alone.
