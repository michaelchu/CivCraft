# Follow-up to the conversion audit, 2026-12-17

The [next review](power-and-renewal.md) updates the questions below on
power, cargo, renewal and active exploration. It includes save migration.

This supersedes the [audit snapshot](final-audit.md) at `1f9e8e1a`.
Six pairs independently read the supplied Steam Conquests 1.22.0.0 program.
Local reports are `final-{fields,dipl,edge,rem,strat,trade}-{a,b}.md` under
`../civ3-evidence`. Addresses are hexadecimal virtual addresses for
[the verified executable](../CIV3_EXE_RESEARCH.md). SHA-256 is
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
These are static observations and arithmetic examples. No runtime
trace or campaign comparison was made. Simulation paths start in
`crates/civcraft-sim/src/sim`.

## The four corrections

| Rule | Implemented behavior and regression |
| --- | --- |
| [VIC-02](victory.md#score) | `politics/score.rs` subtracts actual resisters. The anger field returned by the mood helper is unrelated. A specialist and a resister together earn three points on Regent. The six-person example gives 57. |
| [WON-04](wonders.md#city-effects-won-01-to-04) | The installed Civilopedia chart outranks 4b76c0. `tourist_draw` gives 2 at ages 1000 and 1500, 4 at 1501, and 14 from 2501. Tests exercise all seven boundaries. This intentionally differs from the program. |
| [LAT-36](later-readings.md#airdrops-lat-36) | 44dac0 doubles works before resources. Paratroopers and helicopters share `landing_value`. An enemy road scores 9 outside any work area and 18 inside. Overlap still gives 18, or 274 with visible Furs. |
| [ENV-03](environment.md#nuclear-plant-meltdown-env-03) | 4bb970 checks prior disorder. `production.rs` checks meltdown before updating the counter. A forced roll does nothing on entry, can strike on exit and does nothing after recovery. |

## Added after independent readings

**MAP-03 and CUL-04.** At 4b58af–4b59e1 the first current city of a
nonhuman nation receives four DIFF counts in order. The city table at
68ad5c gives 436840(0,1) for defenders and 436740 for attackers. Both
require city buildability at 4c7ab0. Defense considers offensive and
defensive prototypes, maximizes defense, then minimizes adjusted cost.
A tied incoming defensive record replaces the incumbent (4369f3–436a13).
Offense counts offensive prototypes only, maximizes attack, minimizes
cost and keeps the first tie (436810). RULE gives Settler and Worker for
the two civilian grants. `urban/cities.rs` replaces fixed Warriors and
Archers and shares defensive selection with conversion. With both
technologies and standard units, Monarch grants two Spearmen and one
Archer. The empty candidate case skips that grant in CivCraft.

**LAT-38.** 44e271–85 doubles bombardment improvement value for the same
bit 17 as airdrops. Founding sets it over 21 positions at 4b5476–550b.
Razing clears and restores coverage at 4b6031–3a and 4b6313–63a0.
`agents/bombard_targets.rs` applies this before the road gate. In a work
area an isolated mine scores 512, a mined road 576. With connectivity
and a mutually visible strategic resource the latter becomes 18,432.
The extra 256 colony term at 44e267 follows a pillage check. One reader
traced a prior colony veto and a mask that may also exclude bare
installations. Keep those eligibility questions separate from scoring.

**LAT-19.** The installed 141 PRTO records include 17 alternate records,
each with a single strategy. 42eeda–42ef71 and 575d3b–7c count each
set bit on the selected record. At 575c0e–85 AI creation keeps the
requested ID. Human creation prefers the family member matching mask
20082 hex, otherwise the root. CivCraft uses the existing alternate ship
role sets for all three domains. One Rifleman ordered for defense now
counts only as defense on order and after completion. Human Riflemen
use defense. Old saves cannot recover a previously discarded land or air
choice. Upgrade role selection and other decisions using type capabilities
rather than the selected role still need separate checks.

**WRK-01 and ENV-08.** 4639c7–463a1c multiplies the TFRM point by TERR
movement cost for Airfield, Outpost and Radar Tower. 463ad8–463b34 pools
matching work and tests the threshold after adding this worker's full
rate. 463e27 and 5e97b0 dispatch the completing unit for consumption.
`unit/action_rules.rs` and `mobility/movement/activities.rs` preserve
odd point totals. The audit's two-turn Hills example was wrong. At two
points per tick, Grassland, Hills and Mountains take **one, one and two**
ticks. A one-point worker needs one, two and three. This settles the cost.
The UI command sets a state. The exact delay to first dispatch is open.

**ECO-57.** Propaganda success at 532486–4a3 passes two true flags to
56f6c0. 570b82–93 forwards both. 571329–379 halves draft and forced
labor timers on involuntary transfer unless both sides are human.
`transfer_city_because` now handles conversion and propaganda once.
Timers 9 and 1 become 4 and 0. Trade keeps 9 and 1. Capture retains its
own path. The custom espionage mission system is unchanged.

**ECO-39.** 4c8c62–91 credits 4ba270, which divides 576480's adjusted
cost by the RULE value at 9e9a68 (4 in stock). Forced upkeep sales now
use the seller's cost. A 60-shield Granary on Sid costs an AI 24 and
returns 6 gold. Voluntary sale pricing was outside this trace.

**DIP-06.** 58b6b0–7df scans GOOD records, recipients, then suppliers
in ascending order. 50d723–7b1 finds the supplier's matching group.
Without peace, a future deadline adds one breach. At equality it adds
none. Both lists lose the group. `politics/diplomacy/deals.rs` uses
installed GOOD order within a broken exchange. If Wine and Iron fail,
the Iron exporter takes the single breach even when listed second.
This does not establish exact ordering across several concurrent deals.

**Trade by sea.** The turn refresh 4ff4f1 → 58abd0 → 58a680 enables
flag 1000 hex. 58c684–6b3 tests 579cc0 without a visibility requirement.
57448a–4d2 establishes war between barbarians and other nations.
A foreign hidden-nationality fighter appears barbarian. The first
ordinary combat owner takes precedence in the stack. Accordingly a
barbarian Galley or a lone foreign Privateer closes the step, even in
peace with the latter's real owner. An own Privateer does not. A peaceful
ordinary ship can supersede a Privateer. Other sea paths remain usable.
CivCraft still refreshes on demand. Road checks do not apply this test.

**Village reinforcements.** 56b960–9c5 uses positive owned counts and
substitutes one for each other eligible nation via 576c60. This helper
checks the nation and its technologies, without asking a city's queue
or resources. `environment/villages.rs` now uses `unit_available`.
Three existing Horsemen can satisfy three nations. With none, three
eligible nations can qualify without connected Horses.

## What the readings settle without a gameplay change

- **LEA-04.** 5ce07f requires a land winner. At 5ce13d–198 an attack
  counts defenders on the victim tile. Filter 6 at 5b458a–5b45d3
  counts positive defense of the appropriate class (sea on water, land
  otherwise). At most one selects the victim tile. Otherwise use the
  winner tile, as on defense. A Worker beside one defender does not
  change this. No separate water veto in the selector. Whether a land
  winner can successfully spawn a Leader on water is still unverified.
- **Camps.** 56c5c7 and 56bdb7 require positive activity. At 56bb31–bd0
  a foreign combatant within offsets 0–24 rejects the site even with
  hidden nationality. There is no direct comparison to a starting
  coordinate here. The identity of the extra exclusion bit at 602cc3
  remains uncertain. One setup trace at 5ec461–47e maps selection to
  index minus one. Installed `Conquests/Text/labels.txt` lines 528–532
  list No Barbarians, Sedentary, Roaming, Restless and Raging in order.
  This supports the existing mapping. Random setup and the complete
  setup-to-activity mapping still need corroboration.
- **ENV-06.** 5674c0 swaps an AI observer for the human when applicable.
  567574–625 combines sight with apparent nationality and visibility.
  Cargo delegates visibility to its carrier at 5ca1a2–1e9. The separate
  territory check (567663–735) tests center and neighbors without
  excluding cargo or requiring visibility. Thus an unseen unit can
  trigger proximity contact. CivCraft retains bilateral refresh and
  excludes cargo in the sight branch. 50b97c rejects barbarian targets.
- **ENV-02, ENV-04 and ENV-08.** Lava clears installations and land
  improvements at 4fd330. No direct colony deletion was seen. A new
  owner at or below zero skips the local structure handlers at 5e3039.
  Later cleanup remains open. The disease path excludes passengers
  (5d65ba) and checks fortified, zero-population-cost units on Jungle
  with no city veto (5d68f4). Preserve the Civilopedia terrain rules.
  CivCraft's additional city exemption remains a difference where
  eligible terrain can coexist with a city.
- **COM-17 and GOV-09.** 5cb824 multiplies by the float at 68cc08 and
  truncates. Three attack-4 members give +2 in direct combat, with or
  without the Academy. The national government trigger at 56ce02–73
  tests high weariness and a value strictly above 90. This cannot
  supply a local disorder duration. The Civilopedia still promises effects
  without numbers. The Academy divisor of four and third consecutive
  turn for local overthrow remain project estimates.

## Remaining implementation and evidence limits

**LAT-42 power.** The two edge reports traced the formula and the two
strategy reports identified the unknown fields. 443d70–443ebd starts
each land, sea and air maximum at one and considers types in active use.
For C cities, T regular technologies and I culture income, 443ec1–443f48
starts at `1 + gold/(C+1) + 200*C + 10*C*T + max(0,I)`. With 30 gold,
two cities, five technologies and four culture this gives 515. 56da51–95
increments +1a0 on ordinary acquisitions. Future advances increment +104.
Culture income +1840 differs from accumulated culture +183c.

443f50–444187 adds 20 per available strategic resource and 10 per luxury
per city. For each unit separately truncate the three class-relative
terms with weights 20 bombard, 40 attack, 40 defense. Two land units
with stats 0/2/1 and class maxima 1/3/3 add 78. Add 100 per nuclear unit
and 200 per eligible mapped improvement (flag +f0 mask 4 clear). 4441a9
ranks strict positive scores in descending order, lower ID first on ties.
The [power review](power-and-renewal.md#lat-42-power) resolves snapshot
timing, mapped improvements and stale income and replaces the proxy.

**Exploration and empty tiles.** 44c490 checks exact state 1a on the
continent. 453db2, 455f76 and 45b95f use limits two or one with a war
or plan. 4578df has a separate path. [Live orders](power-and-renewal.md#ai-07-and-lat-19-exploration)
now supply the AI count. At 44dad8–daf8
both occupier and actor must see the same resource. No prerequisite
passes directly, but a gated resource with occupier −1 uses the low five
bits at a735d0. Static reads cannot identify that runtime value. No
assumption about the empty strategic tile has been added.

**ECO-50.** 57101c–571046 and 5fa439–4f add road or rail flags by OR.
Existing 3 OR 1 stays 3. The separate 5e9630 accessor can hide a rail
without the technology. CivCraft stores one effective flag. Preserving
the raw bit as usable rail would conflate those two states. Check tile
rebuild and subsequent transfers before changing representation.

**Upgrade and insolvency.** At 5cf1c0 an Army parent blocks upgrading.
An ordinary transport does not by itself. At 5cf444–4d5 direct passengers
disembark and retest loading in ascending slots. One berth favors the
first eligible passenger. The [upgrade review](power-and-renewal.md#unt-11-upgrade-cargo)
resolves the command gate and failed reload placement. For insolvency 56a116 selects via 689c58 → 447530.
The first strictly positive maximum wins. Distance, experience, role,
population cost and a 500/cost term matter. The precise continent and
guard predicates, random slot replay and some ties after unit deletion
still need checking.

**Diplomacy.** At 43c432–453 either empty list on the exact end turn
forces removal. Two AIs otherwise consult a predicate at expiry.
43c931–43cce7 leaves plain bilateral peace intact and can rebuild mixed
peace and payments as a peace-only proposal. In contrast, failed supply
in a package with supplier peace diverts to declaration at 50d968–973.
[Renewal](power-and-renewal.md#dip-06-renewal) now accounts for mixed
peace. The [later review](targets-counters-and-turns.md) covers counteroffers,
Explore targets and alternate turn schedules. Treaty mask 4, protector exemptions and relocation outside
the declaration loop remain separate from the ordinary breach fix.

The [baseline list](final-audit.md#estimates-and-unresolved-branches)
also retains untested map details, scenario variants, specialized
automation, path replay, victory ties, interrupted rounds and
custom-system differences. No claim of full parity follows
from these readings or from the count of checked rows.
