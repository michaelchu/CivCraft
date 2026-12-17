# Paired review of the final 13 entry points

On 2026-12-17 we checked the [inventory](exe-inventory.md) against the
[stock Steam build](../CIV3_EXE_RESEARCH.md#setup) and CivCraft `86763c6a`.
The [first review](coverage-review.md) covered seven of the 20 candidates
missing from the baseline. This page covers the remaining 13. Together
the topic documents and local reports now cite all 159 likely gameplay
entries classified as `inlead`. That measures address coverage only.
The [13 indirect calls](exe-inventory.md#the-thirteen-indirect-calls)
are a separate set of call sites.

Three readers worked independently from the same disassembly without
seeing earlier conclusions. The local reports in `../civ3-evidence/` are
`round13-one.md`, `round13-two.md` and `round13-three.md`. The sections
below identify the pair for each group. Addresses are virtual addresses.
Examples predict branch outcomes. The original executable was never run.
[Implementation checks](../CIV3_RULES_AUDIT.md#implementation-checks)
describe the corresponding CivCraft tests. C3X supplies names
and locations. The installed Civilopedia and BIQ take precedence.

For repeat checks, the linear disassembly loses alignment at the
transport finder. Read the PE from the actual call target `0x44ee40`.
The online destinations below come from calls at `0x5771d2` and
`0x5d525d`. Their network handlers were outside this pass.

## Trade and cities

Readers one and two checked six entries.

### Network refresh

`0x5e13f0` runs during setup (`0x59f164`). It visits active players
1–31 twice, first for automatic improvements (`0x566470`), then for
`0x58a680(player,0,0,-1)`. It finishes with `0x58b1a0(1)`.
`0x58abd0` skips the improvement pass, calls `0x58a680(player,0,arg,-1)`
and finishes with `0x58b1a0(0)`. Two switches matter independently.

- The turn refresh (`0x4fe571`, `0x4ff4f1`) passes 1. Improvement
  (`0x4b48a9`) and navigation technology (`0x56dc8b`) refreshes pass 0.
  Water paths use `0x1009` or `9` respectively. Both require map knowledge.
  Only the former checks the destination occupier (`0x58c684`,
  `0x579cc0`). A hostile military ship can cut the only route at recount.
  A civilian alone cannot. CivCraft's `environment/harbor_network.rs`
  checks blockades on demand, so a mid-turn display can differ.
- The final argument to `0x58b1a0` controls notices. Setup still rebuilds
  resources and refreshes happiness (`0x58b811`) before the notice test.
  Neither wrapper requests fresh land labels. The second argument of
  `0x58a680` controls that pass (`0x58a6fd`). Matching valid labels feed
  the connection matrix, then air and water links can join groups.

**TRD-07 resolved.** The tile pass at `0x58b345–0x58b410` uses colony
ownership first, otherwise territorial ownership, and needs a valid
connection label and visible luxury or strategic resource. `0x58bb72`
sets City +0x9c for same-owner cities at or linked to that anchor.
Only later does `0x58bc18` require the capital for national accounting.
Two cities cut off from their capital can share local iron. This agrees
with the Civilopedia and CivCraft. The 32-bit mask aliases IDs 0 and 32
at this write. Do not generalize that observation to every resource list.

The occupier check bypasses unit visibility and maps foreign hidden
nationality to slot zero for ordinary observers. The scan can continue
past zero. The final hostility test still matters, so this alone does
not settle all barbarian cases.

### Output and control

`0x4b7e30` clears the three gross yields, counts the center and adds
positions 1–20 only when the tile's signed worked-city ID at +0x6c
matches this city (`0x4b7f56`). An owned but idle hill adds nothing.
Disorder makes food consumption equal gross food, leaving zero surplus.
Otherwise food consumption is population less the count of valid citizens
with a nonzero +0x20 byte, multiplied by the food rate. Gross nine,
four citizens, one flagged and rate two leave three. The status byte's
meaning remains open. The tail calls production, commerce and happiness in order (`0x4b807a`,
`0x4b8081` and `0x4b8088`). A technology refresh at `0x56dd0a`
can recalculate output without demonstrating another turn's payout.

`0x4c2b20` is a separate control check. Index 0 passes directly, 21
and above fail. Ordinary positions 1–20 need valid coordinates after
wrapping and the city's owner. With the unit check enabled, an enemy
with positive attack or defence must also pass `0x5ca190(-1,1)` to
exclude the tile (`0x4c2c93–0x4c2ce8`). A civilian alone passes.
This helper does not reserve the tile. Compare the additional city and
assignment checks in `finance/economy/worker_assignment.rs` before
changing legal assignments.

### Improvement sets

For nonnegative IDs, `0x5ef120` reads and `0x5ef0e0` sets or clears
mask `1 << (id % 8)` at byte `0x1c + floor(id/8)` of the supplied set.
ID 9 uses byte 0x1d, mask 2. Addition at `0x4b40f1` and `0x4b40ff`
writes both City +0x274 and +0x2b8. Removal at `0x4b4774` clears the
first. The second can therefore still contain the ID. `0x4b3af0`
includes government and optional automatic grants before the +0x274
lookup at `0x4b3c49`. A raw bit in the second set cannot prove an
active effect. For example, `0x4122b0` reads +0x2b8. Neither bit
helper maintains counts or validates the ID.

## Unit commands

Readers one and three checked these three routines.

### Returning a princess

The offense, defence and Army paths (`0x4528e5`, `0x454685`,
`0x457a16`) call `0x4510e0` for a princess carrier (+0x1ec differs
from 0xff). Of the two game bits in 0x24000, reverse capture (0x20000)
diverts to `0x451800` even if both are present. The Civilopedia's
`GCON_Short_Game_Modes` distinguishes delivery to one's capital from
delivery to a victory location. Keep this out of general retreat logic.

A missing capital fails. From a city, try an eligible airlift first.
On the same continent a positive path at `0x451237` moves, a negative
one fails and zero falls through. Try loading locally (`0x451297`),
then search own cities on this continent for reachable transport.
`0x44ee40` looks for an undamaged friendly naval transport that can
load the carrier. Rank positive path results p at `0x451390` by
`1 + trunc((M − clamp(M − spent, 0, 9999) + p − 1) / M)` for maximum
movement M. Later ties win. With M=3 and one spent, p=1 and p=2 tie.
Repath to the winner. No ship or a zero repath clears the escort,
sets state 0x1d and immediately calls work (`0x451441–0x451468`).
Success or a remaining nonzero state counts as handled. This provides
no evidence for reserving a ship or waiting indefinitely.

### Upgrade all

The Civilopedia lists Shift-U. `0x576f90` scans live slots in ascending
order, filters by owner, original type and command `0x10000100` via
`0x5d0670`, and sums `0x5cf070` costs. No eligible units and insufficient
gold have separate messages. `0x5770cb` rejects a total above Leader
+0x44 plus +0x48. Two eligible upgrades costing 30 each buy neither at
59 gold. At 60 the player can confirm both. Response zero dispatches
`0x4761b0` online or `0x5773b0` locally. The local pass repeats the
live checks in ascending slot order, calls `0x5cf2e0(0)` and follows
the active selection to its replacement. Network replay and rollback
on a changed second pass were outside the check.

**UNT-11 implemented.** Shift-U asks the Military Advisor for the full
count and price using the three installed `script.txt` sections
`UPGRADE_ALL`, `NO_UNITS_TO_UPGRADE_ALL` and `NO_GOLD_TO_UPGRADE_ALL`.
The selected unit identifies the type even when it cannot upgrade.
`Command::UpgradeAll` revalidates ownership, original type, count, total
and treasury. The second scan in `unit/upgrades.rs` uses stable storage
order and preserves IDs, including selection. The existing single-unit
button and computer spending policy are unchanged.

### Precision strike

`0x5d23f0` checks ability 3, potentially using `0x5cb230` for a second
type. Both outcomes produce the same filter because OR-ing 0x200 into
0xfffe changes nothing (`0x5d2462–0x5d2470`). `0x536b80` receives
selector 2, radius zero and filter 0xfffe. `0x5364b0` checks the one
tile's knowledge bit, obtains its city owner via `0x57a150` and rejects
missing and own cities. Both hostile and peaceful foreign cities pass
(`0x5365ac–0x536610`). A unit alone fails. The improvement test uses
the selector, which lacks that bit.

The stock PRTO air-mission bit 0x10 appears on Stealth Fighter, Stealth
Bomber and both F-15 records (indices 45, 46, 64, 132). The Civilopedia
describes hitting improvements then population (`GCON_Air_Missions`).
CivCraft's `mobility/aviation/bombard.rs` also checks war, range,
visibility and a damageable target. Keep those checks until the full
authorization path is compared. A target lookup alone cannot authorize
a peacetime attack.

## Setup and selection

Readers two and three checked four entries.

### Placement and reveal

- `0x499a76` calls `0x5e2330` first, then `0x499a92` calls `0x5e1140`
  only with nonzero map-section flags at 0x9e6554 and zero byte at
  0x93f75c. `0x4ff6e0–0x4ff718` skips both if byte 0xa49099 is set,
  otherwise places first for nonzero flags offline, then reveals.
  Thus a zero mask skips placement but can still run reveal. Neither
  path establishes a new MAP-02 terrain generation step.
- Placement initializes tile objects, then processes nonempty colony,
  city and unit lists in that order (`0x5e1650`, `0x5e18f0`, `0x5e1f90`).
  Four further helpers precede automatic improvements, connections,
  resource refresh and the city pass. Map +0x210 brackets setup.
- Reveal scans Map +0x40 tiles. True reveals all, false only those
  passing tile slot +0x70. With half-width W, index i gives
  `y=floor(i/W)` and `x=2(i mod W)+(y mod 2)`. Width 10 and index 6
  give (3,1). Every active slot including 0 receives the selected tiles
  (`0x5e23b4`). `0x585b20(1)` runs even on an empty scan. Advance flag
  0x400000 also invokes full reveal (`0x56e1b1`).

### Telepads

`0x5d28b0` clears the output pointer and rejects invalid coordinates.
City success returns true with a null unit. `0x4c8510` needs an effective,
non-obsolete improvement with flag 0x10000000 on the traveler's permitted
building list, City +0x36c below one and traveler orders intersecting
0x10008000. The helper alone supplies no city ownership or distance rule.

Otherwise `0x5d3b50` requires a same-owner pad of a listed type, nonzero
intersections with 0x10004000 on the pad and 0x10008000 on the traveler,
more than one remaining pad HP and raw |dx| + |dy| within the pad's
range. A (3,1) difference requires range four even across a seam.
The first eligible unit wins unless multiple local choices prompt the
player. Invalid selection fails (`0x5d2c20`). In a separate execution check,
reader two and the reviewer traced one point of pad damage at
`0x5d3b0d–0x5d3b1c` or a city usage increment via `0x4c85f0`.

A separate data check found zero low telepad order bits, zero range
and empty permitted pad and building lists in **all 1,995 PRTO records**
across 29 installed BIQs, including repeated variants. To reproduce,
use `scripts/civ3_biq_extract.py`'s `load_biq` and `read_sections` on
every `Conquests/**/*.biq`, decode only PRTO as in `decode` and compare
`PTWStandardOrders & 0xc000`, `telepadRange` and both list lengths.
Even if another order matches a shared high bit, the empty lists block
both branches. Custom scenarios may supply different records.

### Selecting a unit

`0x5d50e0` skips Army passengers and prompts before canceling a terrain
job. Nonzero response aborts. Online play delegates to `0x474500`.
Offline it handles +0x1e8, remembers sea states 1 and 0xf, calls slot
+0x68, then conditionally `0x5c8cb0`. A passenger disembarks if tile
water status equals sea class. Only afterwards does `0x5d533b–0x5d539e`
test maximum less spent movement. An exhausted land passenger on land
can disembark before the already-moved message. Positive movement selects
via `0x4e4440`. This sequence concerns selection and order cancellation.
It cannot establish general movement legality.

Two further dispatch details have only one full trace each. Reader two
resolved selection slot +0x68 to `0x5782a0` on table 0x68add0, clearing
state and order fields. Reader three traced the princess fallback through
`0x46a11d` to `0x468120`, which can fortify or seek shelter. Verify the
active tables and full branches before treating those details as rules.

## Disputed AI branches

These conclusions supersede the corresponding [batch 31 alternatives](archive-30-42.md).
They cover intermediate decisions within LAT-19. Later caps and competition
can still change the selected build.

### Exploration

See the later [target selection review](targets-counters-and-turns.md#exploration-targets)
for the order of checks, local scoring and fallback search.

Readers one and three traced AI-07 from Explore state 0x1a through
`0x466820`. Use the tile continent, or the largest adjacent sea for
a ship in port. On an unsuccessful target search, `0x467aa4–0x467bdc`
ORs 1 into Leader +0x1604 for that region. The non-land branch also
sets 2 if safe in sea (no sinking ability B, technology flag 0x2000
or wonder flag 1), and 4 if safe in ocean (no sinking ability C or
technology flag 0x4000). From zero a fully capable ship records 7.
This is an exploration exhaustion mask. Finding a target then failing
to path to it is a separate exit.

The spare defender gate (`0x455f41–0x455f5b`) needs the low two bits
of +0x1600 clear and **all** of +0x1604 zero. Even 4 alone blocks it.
Apply the [explorer limits](coverage-review.md#defender-sequence-and-map-queries)
after those tests. The attacker checks the same exhaustion entry at
`0x453d8d`. See the [lifetime check](#exploration-reset-timing).

### Exploration reset timing

**AI-07 follow-up, 2026-12-17.** The player remembers failed searches
across turns and normal save/load. A new leader starts with clear flags.
An improved ship can explore again because the eligibility test changes.
The flags themselves remain set.

Three additional readers independently traced the stock build identified
above, without the previous reports. They agreed on the following paths.

| Event | Executable evidence | Result |
| --- | --- | --- |
| Player setup | The nine direct calls to `0x574080` occur in setup routines `0x5ade30` and `0x5afa50`. Both walk 32 leader slots and configure active players. `0x574634` clears EDI. After the active-player check, `0x574703` and `0x57470b` free and allocate the region arrays. | `0x574741–0x574747` writes zero to each +0x1604 entry. This is full leader initialization. |
| Search ends without a destination | Empty scan at `0x4675d4` or invalid target coordinates at `0x4679c2–0x4679de` reach the writer. | `0x467ab3` or `0x467af2` ORs in 1. Ships also accumulate safe depths at `0x467b73` and `0x467bdc`. |
| Target selected but travel fails | `0x467a32` and `0x467a40` leave by different branches. | No new exhaustion. |
| Regional strategy changes | `0x44a3ee` and `0x44a545` modify the adjacent +0x1600 array. | Clearing those strategy bits preserves +0x1604. |
| Save and reload | `0x56520f–0x56521c` copies one word of four bytes per region. The load path zeroes allocated storage at `0x56599c` before copying the saved words at `0x5659d1–0x5659e2`. | Reload restores the mask, including a previously exhausted landmass. |
| Ship gains safe passage | `0x45b86e–0x45b943` accepts a zero mask or a currently safe depth whose bit is absent. The explorer quota follows at `0x45b95f–0x45b98c`. | New capability allows another attempt without wiping history. |

The raw executable has 14 literal +0x1604 occurrences including three
stack references. The 11 references to the indexed leader field at
`0xa76c9c` comprise seven reads and four OR writes. No ordinary turn,
technology, diplomatic or city event cleared this field in the checked
paths. Static inspection cannot exclude every computed address.

**Worked examples.** If player A finds no land target on continent 3,
A's spare defenders and attackers still skip that continent next turn
and after reloading. Player B remains free to explore it. The number
already exploring is a separate limit that CivCraft tracks per unit pass.
For a Galley with neither protection, a fruitless search records 1.
Sea protection allows another search. Failure raises 1 to 3. Ocean
protection then permits another attempt, raising 3 to 7 on failure.
A later loss of protection does not lower the stored mask.

**CivCraft implementation.** This replaces the one-pass lifetime in
`de6c4b0b`. The [shared search](../../crates/civcraft-sim/src/sim/agents/exploration.rs)
records the owner's current region only on a no-target result.
[Attackers and spare defenders](../../crates/civcraft-sim/src/sim/agents/attackers.rs)
and [warships](../../crates/civcraft-sim/src/sim/agents/warships.rs)
consult this memory before choosing exploration. Explicit Explore
orders can still search. Land and sea have separate label spaces.
A ship in port uses the largest adjacent sea.

[Campaign format 0x4B](../../crates/civcraft-sim/src/sim/io/save.rs)
appends exhausted land keys and sea masks. Earlier supported saves
have no recorded searches and start with empty history.
[Format 0x4C](power-and-renewal.md#campaign-compatibility) adds the
active orders separately. [Format 0x4D](routes-prices-and-timers.md#campaign-compatibility)
adds directions and the optional clock. The loader validates owners,
region labels and masks. Tests cover the previous payload prefix,
invalid records and reload of all four legal sea masks.

### Warships

Readers one and three plus an independent tie-break reading traced
role 8 (`0x43010f–0x4301ea`). Require a valid adjacent sea, a foreign
city bordering it and the veteran naval improvement flag 0x20000.
One reader initially counted own cities. `0x50b1d0` jumps over the
increment on equal owners. No hostility test is required there.

Divide own cities by the product of two factors, discarding the remainder.
Use 8 below 75 tiles, otherwise 1. Multiply by 2 at peace, 1 during
war or a war plan (`0x50ab90(1)`, war byte or relation bit 0x20).
Add one, subtract sea role 8, then only if role 8 is buildable add
sea roles 10 and 11 and their extra afloat counts.

- The sea counters include own matching units on that water area
  (`0x42ef55`), current unit orders in own bordering cities
  (`0x42f33f`), and for these roles matching units on those city
  tiles (`0x42f651`). The first reading omitted the water increment.
- `0x44bf00` supplies additional filtered own afloat transports and
  carriers (`0x42e6dd–0x42e739`). Qualifying ships can count twice.
  The offline filter excludes a positive `0x5c1800` result. Two
  follow-up traces identified the +0x220 list as assigned escort IDs.
  Changing an escort target clears the old slot at `0x5c18ee`, adds
  the escort's ID via `0x5c15f0` and records the new target at +0x1c4.
  One assigned ID suffices regardless of distance. Avoid
  extending the same interpretation to all multiplayer states.

**AI-08.** With 12 cities on a large sea, two warships and three
bonus points, demand is 8 in peace and 14 in conflict. CivCraft now uses the
[stock divisor](../../crates/civcraft-sim/src/sim/agents/city_choice/wants.rs)
and adds the second afloat count only for unescorted transports and
carriers. The base sea count still includes escorted ships.

### Tactical weapons

Readers two and three traced `0x430964–0x430b1f`. Require more than one
local defence count, an adjacent sea of at least 75 tiles with a foreign
city and zero local role 15. Let H be the largest tactical stock plus
current orders of any one other active human (`0x44c060(0)`, nuclear
without infinite range). See the [two counters](coverage-review.md#spare-defenders-and-aircraft).
Let N be own cities and S the sea role-15 counter.

- Main sea (Map +0x150) gets `min(N, max(H, floor(N/8)+1)) − S`.
- Other seas get `int(H > 1) − S`. EBX remains 1 at `0x430b0f`.
  The raw result can be negative.

At N=16 and S=0, H going from one to two leaves main demand at three
and raises secondary demand from zero to one. CivCraft retains the strict threshold and now includes current
orders in both tactical and SDI calculations (AI-05).

### Financial veto

Readers two and three traced `0x4355af–0x435629`. A candidate with
any offense, defence or Settler strategy escapes. Otherwise all of
these conditions must hold to zero its score.

1. Income is negative and no free support slots remain. `0x569140`
   floors allowance plus difficulty extras plus exempt units less
   unit count at zero. Both exactly full and over capacity qualify.
2. `0x439950` excludes the advance-count sentinel and requires gold
   allocation strictly greater than science.
3. `0x5724c0(current,0)` exceeds **minimum** research turns. The clamp
   at `0x57642e–0x576471` identifies 0x9e9b10 as the lower bound.
   The call skips the explicit subtraction of stored research at
   `0x5725b8`. ID −1 gives zero and no science on a valid tech gives
   9999. This is a score change, not a prohibition.

**AI-09.** With income −1, gold/science 60/40, minimum four turns,
estimate five and support already exceeded, pure artillery loses its
score. One free slot or an estimate of four avoids this veto.
CivCraft's [unit scoring](../../crates/civcraft-sim/src/sim/agents/city_choice/units.rs)
now checks all strategy bits. Positive upkeep can coincide
with no free slots. Its [budget facts](../../crates/civcraft-sim/src/sim/agents/city_choice/facts.rs)
now use free support and full research cost for this veto. Building
valuation retains its separate estimate of remaining research time.
