# Production and Military Academy review

2026-12-17, Steam Conquests 1.22.0.0, executable SHA-256
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
Hex numbers in instruction references are virtual addresses. The local
`civ3-evidence/closure-*.md` reports were derived independently before
comparison with Rust. Readers first and second traced combat, first and
contest traced buildings, second and contest traced unit selection and
the caller. Wants A and B traced demand. Plant and land followed the
tile flags and checked the earlier readings. This is static evidence.
No stock game was run.

## COM-17 Military Academy

**Executable result.** In all eight direct calls to 4a7a90, the Army
addition is the same with and without an Academy. Neither the bombard
argument nor the ignore-defence argument bypasses 4a7d44–75. The calls
are 4a9832, 4a9ee2, 4aa285, 4aac0d, 4ab1f5, 4ac799, 4adfde and 4ae003.

1. 5cb670 accepts an Army or resolves the unit's containing Army.
   5cb791–7cc matches passenger transport IDs and sums the corresponding
   attack or defence getters (5cd2c0 and 5cd420). An empty sum gives zero.
   The separate getter for an Army shell uses a rounded member mean.
2. 5cb824–82e multiplies the sum by the float at 68cc08,
   0.1666666716337204, and truncates via 668a3c. The PE has one direct
   reference to that constant. Integer division by six produced identical
   results for every total from 0 through 96, covering four times the
   maximum stock PRTO attack (24) or defence (18).
3. 4a7d48 and 4a7d57 add both bonuses before percentage scaling.
   Three members with attack 6 give 6 + 3 = 9. With unmodified defence 3,
   the defender's odds are 1024 × 3 / 12 = 256 in either Academy state.

**Flag check.** Installed conquests.biq BLDG 57 alone has
`wonderCharacteristics & 0x10000`. Its small-wonder flags 0x402
separately require a victorious Army and permit construction
(4c7bf3, 566930 with mask 2). Mask 4 there increases capacity and belongs
to the Pentagon. The ordinary improvement test at 431367 uses +ec,
not the Academy field +f8. The 15 direct 4390f0 calls use bits 0–14.
None of the 27 direct 5667e0 calls asks for bit 16. In particular
4a7bdc and 4a7c70 ask for mask 4 against barbarians. Neither reader
found an alternative Academy multiplier or a direct +fa byte check.
This bounds the conclusion to the examined paths.

**Conversion decision.** The installed Civilopedia, BLDG_Military_Academy
line 5692, explicitly promises better combat effectiveness. It takes
precedence and supplies no number. Under the existing owner decision
CivCraft keeps the provisional divisor 4 for an active Academy, giving
6 + 4 = 10 in the example. The Rust constant and regression test now
identify this as an estimate. The stock odds calculation is settled.
An exact numeric benefit satisfying the text is still undetermined.
Do not treat the estimate as an extracted stock rule.

## LAT-19 production

The audit's scored contest has independent checks for the entry and
return paths, demand, the two scoring loops, adjustments and ties.
The earlier [formulas](coverage-review.md#production-decisions) and
[routine review](routine-review.md#disputed-ai-branches) still apply
where consistent. The following findings supersede the earlier partial
check. The scope is ordinary computer-controlled cities in stock play.

### When the contest runs

City vtable 68ad5c slot +58 points to 438a90. It clears the prior order
before scoring (438ac2). A valid queue wins before entry. Founding,
completion of a unit or building, and Wealth use the true argument
(4b5a7b, 5c1fcf, 4c0740, 4c0d32, 4c1026). Captures, invalid orders,
war and lost wonders use false (57152c, 4c0344, 4c0c40, 4384dd, 438a82).

438b92 and 438c98 permit a shortcut with true and neither fighter
category forbidden. Filter 6 at 5b4350 counts land units with positive
defence. With none, 42da80 chooses the cheapest fighter. With one,
it also needs at most two cities, population one, no stored food,
production income above one and no war or planned war (50ab90).
Defence rows precede offence and only a lower cost replaces the choice.
A Warrior costing 10 beats a Spearman costing 20. A tie favours defence.
The completion path now reuses the founding helper after the worklist.
The normal contest can still choose a Spearman in an empty city.

The contest starts at **42e430**. The previously cited 42e0a0 is inside
the capture-mode helper at 42df10. The contest has one return, 435755.
430e9e initializes best to INT_MIN and clears order type. Buildings
(430ebf) and then units (432ac0) use strict buildability checks.
432a71 and 435716 skip only smaller scores. The last equal row wins,
including at zero. Without candidates the stock output type stays zero.
CivCraft retains its fallback for impossible orders.

### Demand and city surroundings

- 42ef04–42f715 counts live units and orders separately by location.
  In port only strategies 8, 10, 11 and 17 add to the sea total. A tactical
  missile physically at sea or on order can count. One in port no longer
  does. Spare counts now omit the old order being replaced.
- 42e6ab–d2 and 44bf00 count live same-land Settlers without an assigned
  escort. This term enters field defence and the wartime limit at 4308ad.
  One guarded and one unguarded give one here even if another is ordered.
  Total Settlers still enter the land tests and final subtraction.
  42f061–219 instead uses Army capacity including the Pentagon, adding
  capacity less one for offence and one for defence.
- 42e7ac–d6 and 44c490 count active exploration state 0x1a independently
  of the Explore role. 42faf9 and 42feff test this state on a landmass of
  at least 75 tiles. 42fef3 excludes human owners from Explorer demand.
  [Live Explore orders](power-and-renewal.md#ai-07-and-lat-19-exploration)
  now persist for computers. Human non-worker automation counts as Explore.
- 42e8a2, 50b3e0 and 5799c0 pick a single city on that landmass for
  the camp bonus. Minimum distance must be below ten. Ties favour the
  first camp in map order, then the first city slot.
- 42ebdd–42ecb5 scans native offsets 25–80 on the same landmass,
  skipping water and tile bit 17. Founding sets this bit across offsets
  0–20 (4b5472–550b). Razing clears it and restores surviving city
  coverage (4b6031–3a, 4b6311–63a0). A claimed tile outside every work
  radius counts. An unowned tile inside one does not. This also identifies
  the LAT-36 flag at 44dac0. The landing scorer now uses the same coverage test.
- 42f77a–952 initializes nine maxima to one and compares buildable
  attack, defence and bombard separately within land, sea and air.
  42f989–fd83 takes the greater of field defence and garrison deficit.
  More than one defender unlocks the field and nuclear sections.
  430cfb–d59 redistributes naval deficits. 430d69–e95 caps roles other
  than 0, 1, 10, 12 and 13 when fighter demand exceeds one. Below one a
  single draw raises offence or defence to one.

### Scoring and order

At 431de8–431fef the happiness terms work in both directions.
5666f0 checks an active doubling wonder for the building being valued.
439800 counts copies of the building named by the candidate's +84 field.
Only two stock BLDG records have that target. The Oracle (35) adds
8 per Temple (3), Sistine Chapel (38) adds 24 per Cathedral (10).
Three Cathedrals contribute 72 before luck. Conversely an active Chapel
raises a Cathedral's local term from 24 to 48 when entertainers are present.

The separate plant passes use production, then lower maintenance, then
lower pollution. 42ea35–42eb1f compares active physical and automatic
plants for construction. 4357d0–43594d compares physical plants for sale
against automatic-only grants. The nonhuman turn calls that pass before
435960 at 4c6198–61ab. Hoover Dam supplies a Hydro Plant. A tied Solar
Plant qualifies for sale. Two built plants alone supply no such benchmark.
The normal CivCraft sale limit still applies.

| Unit strategy | Attack / defence / bombard weights | Test address |
| --- | --- | --- |
| Offence | 7 / 3 / 0 | 432ae7 |
| Defence, Explore | 3 / 7 / 0 | 432e5f, 4334d1 |
| Artillery, air bombard | 0 / 3 / 7 | 4331a9, 433b4c |
| Cruise missile | 0 / 2 / 8 | 4339ce |
| Air defence | 7 / 2 / 1 | 433d2a |
| Naval power | 4 / 3 / 3 | 433eeb |
| Air transport | 0 / 10 / 0 | 434106 |
| Naval transport, carrier, missile transport | 2 / 7 / 1 | 43425e, 434463, 434c65 |

Each weighted strength divides separately by its group maximum.
Other roles start from flat values. Role-specific movement, abilities,
range and flat additions feed quality. Multiply by positive demand.
The installed 141 PRTO rows each have one strategy. The 17 alternate
rows 124–140 follow all 124 primary entries in base order (5a34ec–525).
CivCraft now scores primary roles before alternates. Rifleman offence
at 16 precedes Infantry offence at 18, then their defences at 124 and
125. This controls both luck order and the last tie. The budget veto
uses the individual row's role, exempting offence, defence and Settle.

4321f5 and 435018 give positive totals 1 plus two draws from 0 to 8.
Delay where applicable subtracts remaining cost divided by twice shield
income (at least one), clamped to zero. Both readers verified the shift
at 4325f1. With 30 shields missing and income 4 the penalty is 3.
43293f and 43562d reward any preferred category by 5/4 through two cities
and 2 thereafter. A nonzero never mask covering all categories sets
INT_MIN. Stock RACE defaults have zero in that field. 4329d2 adds the
free-unit term after suppression. The final conditional unit multiplier
of four needs a capture-mode rule via 42df33 (mask 0x24000).

### Limits of the check

The independent results establish the contest and the corrections above.
They do not guarantee identical campaigns, exact random streams, every
rare unit ability, or equivalence of helper inputs such as candidate sites
and projected income. Human governor history and overrides, regicide,
capture variants and telepads are outside this stock AI decision. The [follow-up](follow-up.md#added-after-independent-readings)
preserves alternate strategies on orders and built units. The [Explore route review](routes-prices-and-timers.md#explore-routes)
traces queue reuse, cost, ties and saved steps. Exact paths in mixed stacks,
role changes on upgrade and multiple same-turn plant sales remain unverified.
