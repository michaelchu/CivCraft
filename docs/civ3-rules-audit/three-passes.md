# Remaining Conquests checks, 2026-12-17

Six independent static reports in the local evidence directory. The first
three, `three-passes-{one,two,three}.md`, paired one and two on combat, one and
three on strategy, two and three on units. The second three,
`three-more-{a,b,c}.md`, paired A and B on diplomacy, A and C on bills and
starts, B and C on structures and culture. Readers worked without earlier
conclusions. Addresses below are hexadecimal virtual addresses in Steam
Conquests 1.22.0.0, SHA-256
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
C3X names aid navigation. Examples describe branches or CivCraft tests.
No running Conquests game was observed.

The [later production and Academy readings](production-and-academy.md)
supersede the LAT-19 partial status below, confirm COM-17 arithmetic
and identify tile bit 17 as city work area coverage.

## Combat and the four audit decisions

- **COM-17 remains pending.** The odds routine at 4a7d44–75 adds
  5cb670 to each side before multipliers. It scans matching passengers,
  sums attack or defence and multiplies by the single at 68cc08
  (0.1666666716) at 5cb828, truncating via 668a3c. The separate Army
  getters average member strengths. Neither reader found an Academy
  switch in the bonus. A sum of 12 adds 2 here even with the Academy.
  The Civilopedia explicitly promises greater effectiveness (line 5692).
  Keep the owner's divisor 4 with the Academy (3 for 12) as an approximation.
  Resolving this needs evidence of another effect or a definite magnitude.
- **COM-59 checked.** 58c4f6–59f and 58d0c0–135 skip the stop for own
  territory or treaty mask 2. Peace by itself gives no exemption. One path
  takes the greater cost, the other replaces it using remaining movement.
  The passage test is reciprocal in stock play. Keep the Civilopedia
  rule and CivCraft's existing military access handling.
- **LEA-22 checked, closed by source priority.** City floors feed the
  positive shield and commerce tests at 5e6e8e–9a and 5e73dd–e9.
  Before later reductions a capital with 4 commerce gets 5 while the turn
  is below the Golden Age end. Keep excluding the centre under the
  project's reading of citizen laborers in GCON_Golden_Age, lines 1061–63.
- **LAT-19 was partial at this stage.** See the production loop below. These checks
  resolve the two former `part` rows without claiming every city weight.

### Combat changes

**COM-64.** At 5c2404–74 an attack already used requires Blitz on
the type or the common Army member type (5cb230 rejects mixed types).
5c3e8e–ea6 charges one movement point and sets the attack flag. An Army
on ordinary improvements pays neither. A barricade spends everything
and sets the flag even for an Army. The action has no passage exemption.
CivCraft now checks both eligibility and payment. Cavalry can remove a
railroad but cannot immediately pillage the road. Modern Armor can.

**COM-65.** Both 5c3f41 and 5c3710 lead to the final test at 5c3b82–d5.
A successful terrain bombard needs PRTO `createsCraters` and no surviving
improvement in mask F000001F. It sets 100 hex without a second roll.
A surviving road under rail or Fortress under a barricade prevents this.
5c3c29–3f excludes city and colony sites from this terrain action.
The stock BIQ has 19 positive records covering 18 distinct names
(F-15 twice). The native catalog stores the flag separately from visuals.
Tests cover a final road and mine hit and a surviving road.

**COM-66.** One HP stops bypass the kill at 4ab0b8. A lethal hit
(4aae57–77) reaches 4ab08c with the attacking argument false. The regular
kill routine promotes below Elite (5cdc2d–66) or tests Leader eligibility
at 5ce070–137. An eligible Elite land winner gets 1/32, or 1/24 with
Heroic Epic, at its firing tile (5ce246–78). Existing exclusions for
barbarians, Army membership, a previous Leader and a living Leader stand.
CivCraft now lets lethal guns such as the Hwach'a gain ranks despite zero
melee stats. A test replays the same kill with a Veteran due for promotion
and an Elite. Only the latter makes a Leader. Aircraft cannot make one.

**COM-55.** 4e1d65–75 spends movement on ordering interception.
5d5c9e–d1 needs air, state F and movement. 5d5faa–b6 spends it and
clears the order after interception. The normal leader update reaches
5d6d3c via 56d3a0 and 5d65b0 (4ff115–135, 4ff340–36a). This narrows the
refresh to unit processing. See [timing by mode](targets-counters-and-turns.md#alternate-turns).

## Strategy and diplomacy

**LAT-19.** After the [financial veto](routine-review.md#financial-veto),
4355af–710 can multiply zero by 2, 5/4 or 4 without restoring value.
A matching avoidance mask can replace it with INT_MIN. The best starts
at INT_MIN (430e9e). Buildings at 432a6d–85 and units at 435712–745
skip only strictly lower scores. With building 0 and units 3 and 7
both scoring 0, unit 7 wins. Building 1 beats both. This agrees with
the late tie in `choose_city_order`. Early exits, avoidance coverage
and remaining individual weights still need a complete comparison.

**LAT-42 implemented.** 4441a9–236 ranks positive powers from 31 down,
lower ID first on ties. 444224 writes active IDs to A74F0C + 4 × rank.
Thus A74F84 is rank 30, the runner-up. At 43b1cb–211 only a human
ranked 31 with power strictly above twice that rival doubles the running
score. With a rival at 100, 200 fails and 201 passes. Apply before resource
trade and shared-war reductions (22 doubled then multiplied by 3/4 gives
33). The [power review](power-and-renewal.md#lat-42-power) supplies
the formula and interturn snapshot used here.

**LAT-36.** Missing land target at 44d91c–947 goes via 44db21 to
44da17. Both proximity and nearby empty counts drop out. Tile scoring
continues from 1. Bit 17 doubles the subtotal before the matching
resource bonus, so 9 with that bit and strategic goods gives 530.
44dad8–af8 compares occupier and dropper resource results. For occupier
−1, 5e9710 still forms an address. 56d5a0 accepts no prerequisite
directly, otherwise the bit index can come from A735D0. Its runtime
contents remain unknown. The [later readings](production-and-academy.md#demand-and-city-surroundings)
identify bit 17 as city work area coverage. The shared landing scorer now applies it.

**Pacts and declarations.** 5c402e checks a caller flag, often victim
owns the tile (5c7e79–94), sometimes supplied true. 50aa00–aac9 also
checks enemy presence on owned land during turn processing. The stack
helper 579e20 considers visibility, combat ability and hidden nationality.
Treaty masks 1 or 4 can call a third party. A declaration alone does not.
50bbe3–bcfc counts one visible incursion when passage or trespass ≥512
qualifies. No relocation in that loop. Other callbacks, mask 4 and
CivCraft's broader invader scan and protector exemptions need comparison.

**Deal expiry.** 43c432–4a7 removes a one-sided deal at equality.
Two AI sides otherwise consult 43b420 when due. Incoming alliance cancels,
embargo cancels outside war with its target. Protection cancels for an
unshared partner war or zero wars/plans at 50ab90(1). Incoming resource
checks 56a7c0, outgoing checks failure of 56a7f0. False leaves the bundle
in place on this pass. Undoing peace can declare war at 50d2bf.
Against a human, 43c931 leaves peace alone when each count is at most one.
Peace plus GPT instead removes the GPT, skips undoing peace on both lists
(43c9e7, 43caa1) and rebuilds a peace-only proposal (43cba7–ccba).
The [renewal review](power-and-renewal.md#dip-06-renewal) traces
acceptance, confirmed refusal and the supply records.

**Failed supply.** 58b73e–78b calls 50d6b0 with blame enabled even
without a test of intent. A matching nonpeace supplier bundle with a
future expiry increments the recipient's record against the supplier
(50d775–7b1). Failure on turn 19 of 20 counts, turn 20 does not.
Peace in that list diverts to declaration at 50d973. Cleanup at 575692
passes false. CivCraft already tracks exporter and deadline. Which
external causes enter this path and two-way disconnections remain open.

## Economy, units and map

**GOV-11 implemented.** Draft calls 575900 at 4bbfb9. Initialization
at 575c97 and 5ca5b8 clears movement spent. 4bbfc3 sets experience to
Conscript. Population falls at 4bc000. The drafted Rifleman now has
full normal movement. Upgrades explicitly exhaust at 5cf441.

**WRK-04 implemented.** 463e64–463f02 scans native offsets 1–20
from 5f66a0, wrapping and rejecting unavailable tiles. The first owned
city accepting outside production at 4bc030 gets up to ten shields,
capped at cost. The northeast neighbour (+1,−1) beats the older west
neighbour (−2,0). CivCraft now uses `tiles_round` for these ties.
At 4639cc–463b34 the first work call adds full job output, exhausts
movement and pools matching jobs. Two new points plus four stored can
finish a six-point job. Command-to-first-call timing still needs tracing.

**Upgrades.** 5cf285–3b1 checks the old class facility and spawns the
new type. 5cf444–4d5 disembarks passengers in slot order and retests
5d4970 for each. With one berth the earlier eligible passenger wins.
575d3b–6e counts replacement strategy bits. Subsequent ship task choice
remains open. CivCraft retains unit identity and applies the
[unload and reload checks](power-and-renewal.md#unt-11-upgrade-cargo).

**Rates and blockade.** 52c120 and 52c310 use the current government
cap, as does the AI branch at 446ac9. These paths do not settle human
slider availability in Anarchy. Keep the Civilopedia research halt.
579cc0 returns −1 on an empty tile, zero for a lone armed barbarian
or masked foreign privateer and can prefer a later nonzero combat owner.
One trace follows 58c684–6b3 through flag 1000 hex to the war lookup
and 57448a–4d2 initializes hostility to zero. Confirm which trade
callers set the flag before generalizing this result.

**Insolvency.** At 56cd00–df4 a zero draw out of four pays units
first. Otherwise buildings go first. Equality pays. A shortfall spends
available gold and, at player difficulty ≥1, tries one loss for that
bill. 56a116 selects a unit. 56c370 and 4c8b40 scan cyclically from
random city and building slots, excluding wonders, capital and growth
enablers and requiring maintenance. 4c8c62–cc3 credits sale proceeds,
handles eligible shields and removes the building. Starting with zero,
two bills of 3 and a sale of 8 can leave 5 and save the unit, or cost
both and leave 8. 448043 is a separate AI disband path. CivCraft uses
the same bill priority on shortfall, but skips the order draw when
solvent and draws a building start only for an eligible city. The [next pair](follow-up.md#added-after-independent-readings)
confirmed the sale divisor and adjusted cost. Exact slot replay and
some selector inputs remain open.

**Culture.** 4c2741–62 and 4b2e20 require a valid living enemy origin
for initial resistance. 5023c0 uses rounded 100 × owner/origin culture.
There is no zero check. Assuming masked x87 exceptions, positive/zero
and zero/zero yield low word zero after integer conversion. No runtime
control word was observed. Retain the Civilopedia-based floor of one.
At 56fe1c–60 and 57000e–40 refusing conversion increments the former
owner's record of the recipient. 442001–037 supports the existing
attitude subtraction capped at ten. For propaganda mission 6, 52e510
uses government spy or diplomat rank with offsets −30, 0, 10, 25 at
689690 before clamping to 0–100. 5323f5–47d applies citizen modifiers,
caps at 95 and requires at least 75 percent success. Base 70 and rank
2 give 80, matching race alone raises that to 95. Three of four suffice.
The custom espionage system stays.

**Structures.** 4fd330 names airfield, outpost and radar removal,
clears F000001F and sets 40 hex on land. An ordinary colony misses
those three handlers. 5e3035–3b exits for new territory owner ≤0 before
colony and installation handling. Later cleanup is still unverified.

**Starts and poles.** 5ae94d tests 40 hex. A cyclic race search
favours an unused eligible candidate sharing culture group and continent
with any marked peer (5aea15–95). Fallback at 5aeadd drops the peer
condition. This assigns races to starts. At 5fe35f–47e diagonal group
repair respects both wrap flags. Out-of-bounds neighbours skip reads.
One reader also found skipped initialization of those slots. Their
initial contents are unknown. This provides no polar terrain mandate.
Keep Genesis and the explicit WrapX ocean rule.

## Installed scenario settings

VAL-03 applies to the base game. Of 29 installed BIQs, six enable
plague. Loader 5f2525–35 supplies the switch tested at 4fe5e8.
Decompress with `scripts/civ3_biq_extract.py` function `load_biq`.
For these files take the final GAME, check count 1 and slice the declared
record length starting 12 bytes after the tag. With little-endian i32
n at payload +8, read the raw options word at 12+4n and six i32 values
at 5316+8n. The plague byte at 0x1c5d+8(n−31) precedes six signed i32s.
Raw options alone do not establish final player setup. Thresholds below
are VP, elimination, city culture, national culture and the two percentages
in file order. Paired MP files share thresholds and plague settings.

| Scenario | Options hex, single / MP | Thresholds | Plague and stored parameters when on |
| --- | --- | --- | --- |
| Mesopotamia | 1a000 / 1a208 | 5500 1 20000 100000 66 66 | Off |
| Rise of Rome | 8001 / 8209 | 10000 1 20000 100000 20 50 | Off |
| Fall of Rome | a400 / a608 | 35000 8 20000 100000 40 40 | 350 20 10 30 50 4 |
| Middle Ages | 2b009 / 2b209 | 30000 1 20000 100000 25 25 | 1346 50 50 100 100 1 |
| Mesoamerica | 8051 / 8259 | 10000 1 2000 7000 35 50 | Off |
| Age of Discovery | 6010 / 6218 | 35000 1 4000 20000 50 50 | Off |
| Sengoku | 880d / 8a0d | 10000 1 20000 100000 35 35 | Off |
| Napoleonic Europe | 2001 / 2209 | 60000 1 20000 100000 40 40 | Off |
| WWII in the Pacific | 2001 / 2209 | 40000 10 20000 100000 66 46 | Off |
| Ancient Treasures | a200 | 30000 1 20000 100000 66 66 | Off |
| The Three Sisters | 20200 | 30000 1 2000 7000 35 50 | Off |
| New Alliances | 8a09 | 50000 1 10000 100000 66 66 | 925 5 60 30 150 3 |
| With Plague | 0 | 50000 1 20000 100000 66 66 | −700 5 100 80 1000 3 |
| conquests | 40000 | 50000 1 20000 100000 66 66 | Off |
| MPTournament | 8200 | 50000 1 20000 100000 66 66 | Off |
| Cheaper Upgrades, MPFastCiv3Conquests, No Civ Traits, No Unique Units, Quick Civ | 0 | 50000 1 20000 100000 66 66 | Off |

The base file stores the same six parameters as With Plague. Its disabled
switch wins. Scenario settings are evidence only. No scenario loader,
plague simulation or alternate victory mode was added.
