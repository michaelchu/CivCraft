# Conquests conversion coverage review

Reviewed 2026-12-17 against CivCraft `f1a9a331`. The original review
was documentation only. The [implementation checks](../CIV3_RULES_AUDIT.md#implementation-checks)
track the subsequent gameplay changes. The baseline had 343 rule rows
(308 built, 35 closed). Six had partial checks. COM-17 even had both a
pending decision and a built status. A status describes a particular
decision, not every branch of its implementation.

The first pass through the audit added five researched
rows. DIP-13, AI-04, AI-05 and AI-06 identify differences with definite
evidence. AI-07 records an exploration branch whose mask was later decoded in the
[follow-up](routine-review.md#exploration). Three earlier partial checks now have paired readings
(ECO-50, ECO-57, LEA-19). A [later check](three-passes.md) completed COM-59 and LEA-22.
The [production review](production-and-academy.md) completed LAT-19.

## How to follow the evidence

1. [Batches 1–29](archive-01-29.md) and [batches 30–42](archive-30-42.md)
   identify the original reports, formulas, exceptions and disagreements.
   Read these as historical records. The findings below supersede the specific
   disagreements they address.
2. [Address inventory](exe-inventory.md) accounts for all 1,024 C3X rows.
   The scanner found 20 likely gameplay routine entries without exact
   baseline citations. Seven were selected for paired investigation.
   The [other thirteen](routine-review.md) now have paired readings too.
   The thirteen indirect calls belong to a different category.
3. This page records the follow-up checks. Each pair worked separately
   from the assembly and original file without the archive conclusions.
   Local reports are in the sibling `civ3-evidence/` folder. Keep them
   outside Git. No conclusion here claims runtime observation.

The local executable's SHA-256 matched the [research guide](../CIV3_EXE_RESEARCH.md)
and a fresh disassembly matched `civ3.asm` byte for byte. Both BIQ fixture
checks passed. All executable addresses below refer to that build. The
[Civilopedia and installed rules](../../AGENTS.md#gameplay-authority)
take precedence. The Worker tile check illustrates why a field name alone is insufficient. The tables distinguish
the tested branch from any interpretation that still needs evidence.

## Production decisions

Local pair `coverage-a.md` and `coverage-b.md`, with additional checks in
`partial-a.md` and `partial-b.md`. See [batch 31](archive-30-42.md)
for earlier competing readings. These are intermediate scores and gates.
Other conditions can still eliminate a candidate. Divisions of nonnegative
integers discard the remainder. In this section N means own cities and
O means optimal city count. A planned war can count as conflict.

| Question | Result and discriminating example |
| --- | --- |
| Which sea gets the transport bonus? | `0x43025a–0x4303bf` requires a valid adjacent sea of at least 75 tiles and sufficient local defenders. Only the sea matching Map +0x150 gets the extra 2 when **N < 2O and a positive site exists**. `0x447ee7–0x447f90` and `0x448255` set Leader +0x40 mask 4 for a positive `0x444250` score, clearing it on failure or the 512-city cutoff. At N=8, O=6 with a Harbor, one transport and a site, demand is 1 + 2 + 2 − 1 = 4. Without a site it is 2. See the [main sea calculation](#defender-sequence-and-map-queries). |
| Which Settler cap? | `0x430719–0x43075a` requires N plus national Settlers below 2O and the positive site bit. `0x4307e9–0x430881` separately requires orders below **max(N/2, 3 in peace or 1 in conflict)**. Two orders at N=4 in peace pass this second gate, three fail. |
| Which role demands can exceed the military cap? | At `0x430d69–0x430e95`, M is the larger attack or defence demand. If M > 1, roles 2–9, 11 and 14–19 are capped at M. Naval transport, Worker and Settler are exempt. M=3 brings artillery 7 down to 3 and leaves transport 7 alone. M=1 skips the cap. Below 1 the program raises one of attack or defence to 1 at random. |
| How costly is delay? | On the delay paths `0x43253f–0x4325f7` and `0x435159–0x435211`, subtract `max(0, cost − stored) / (2 × max(1, output))` once, flooring the score at zero. Twenty shields remaining at five per turn cost two points. See `order_delay` in [city_choice.rs](../../crates/civcraft-sim/src/sim/agents/city_choice.rs). |
| Which buildings lose their score? | `0x439130` returns false when either wonder bit 4 or 8 is set. Only those wonders reach the veto at `0x432844–0x432889`. It applies when defence shortfall equals the target, size is 1 with food surplus below 2, or shields are below 2. A defended size-2 city with one food and two shields passes the yield checks. See `0x42d8c0` for shortfall and `0x438d60` for the target. |
| Does emergency defence always win? | No. At `0x42da80–0x42dbad`, two ascending scans share a strict minimum cost. Defence wins a tie, then earlier type ID. An eligible 10-shield attacker beats a 20-shield defender. This confirms [AI-02](ai-map.md), separate from the ordinary scoring contest. |

### Spare defenders and aircraft

The pair above independently rechecked the national threat calculation.
The original batch 41 retains only one written report. These checks cover
the branches described here, not all the other claims in that batch.

- **LAT-46.** `0x454ff8` rejects scores no higher than the incumbent.
  `0x455096` rejects longer trips. With score 600 in two turns, neither
  600 in one nor 700 in three wins. 700 in two does. This agrees with
  [attacks_nearby](../../crates/civcraft-sim/src/sim/agents/attackers.rs).
  See the [longer-trip predicate](#defender-sequence-and-map-queries).
- **LAT-47.** `0x44bd40` counts each qualifying hostile air unit with
  positive bombard strength once if its nearest own target city is within
  operational range. The nearest-city calculation is `0x5799c0`, distance
  at `0x9e5ce0`. One aircraft reaching three cities counts once. Two reaching
  the same city count twice. The detectability test at `0x5ca190` must
  be distinguished from ordinary tile visibility.
- **SDI.** `0x44c060` scans other active human nations. For each nuclear
  type it sums live units (Leader +0x15f0, writes at `0x575d7c` and
  `0x5cad35`) and current orders (+0x15f4, writes at `0x4b6d54` and
  `0x4b6e4e`). Future queue slots are not established by those writes.
  `0x42e768` and `0x42e79c` take separate maxima by ability index 0x14.
  One reader called this stealth. `0x5f4750` shifts by the index, and
  installed PRTO records 27 (Tactical Nuke, `0x810000`) and 28 (ICBM,
  `0x110400`) distinguish bit 20, infinite bombard range. Stealth is bit 21.
  At `0x431ba7–0x431bf8` the addition is **16 × (1 + N/4 + both maxima)**.
  With eight cities, two tactical weapons plus one under construction from
  one rival and four ICBMs from another, the addition is 160.
  [CivCraft](../../crates/civcraft-sim/src/sim/agents/city_choice/wants.rs)
  now counts live weapons and current production by nuclear and infinite
  range flags. The earlier live-only result was 144. Future queue entries
  stay out of the count. See [tactical demand](routine-review.md#tactical-weapons).

## Research and Anarchy

Both `coverage` readers followed the values through the callers.

**LEA-13.** The normal credit at `0x56cbf8 → 0x56c230 → 0x56c2f1`
calls `0x4b39f0(1, false)`. It adds city science and specialist science
and bypasses the optional multiplier. `0x56c2fe` writes that sum into the
nation's accumulated beakers at +0xf8. Later, `0x56cdf6 → 0x56e370`
recomputes a rate with the Age of Science multiplier at `0x56e3fa`.
It tests for positive output, advances elapsed turns and reloads the bank
at `0x56e415`. It does not deposit the scaled sum there.

The scaled rate also affects the required beakers at `0x576365–0x576426`.
For positive rate R on the current project, bound outstanding cost between
R times remaining minimum turns and R times remaining maximum turns,
then add the bank. Eight regular beakers plus four specialist beakers
deposit 12 but give a rate of 15 during the age. With two turns to the
minimum the lower bound adds 30. This is why an estimate alone cannot
verify actual credit. CivCraft keeps the explicit **25% research bonus
for 20 turns**, started in the capital, under `GCON_Age_of_Science`
and `GCON_Leaders` (Civilopedia lines 1084–90 and 1495–99).

**LAT-37.** The domestic advisor science and luxury routines `0x52c120`
and `0x52c310` read the government rate cap. Installed GOVT
`scienceCap` is 10 in all eight records, including Anarchy. Click and
drag callers include `0x529bcb` and `0x52a37d`. The buttons at
`0x52cb70–0x52cbb8` require a positive city list count (+0x401e).
Raising science from 6 by 3 with luxury 3 and tax 1 gives 9/1/0.
Neither reader found an explicit Anarchy veto in these paths. Whether
the controls are reachable and remain enabled throughout a revolution
is still open. `GOVT_Anarchy` (lines 7891–95) settles research output,
not slider access. Keep the current lock pending evidence.

## Wonders, Workers and ships

Local pair `paths-a.md` and `paths-b.md`. Read these with the
[entry-point inventory](exe-inventory.md) and the production table above.

**Concurrent wonders.** The city ID lookup at `0x543650` reads Game
+0x4f8. Completion is tracked separately at +0x4fc. Neither alone
answers whether two cities may start the same wonder. The AI candidate
loop at `0x430ec3–0x430ecf` passes the strict flag to `0x4c7580` and
skips a rejected candidate. `0x4c75b9` forwards the flag to `0x576740`.
Both readers locate the owner filter and current order or queue scan
at `0x57684a–0x5768f2`. Batch 25 B line 8 also identified the restriction.

If one city queues the Pyramids behind a Spearman, another city of that
nation cannot select the Pyramids on this path. A rival can still compete.
The scan includes Great and Small Wonders. A false flag bypasses it, so
this result cannot be extended to every screen or to continuing an order.
CivCraft's [city_may_consider](../../crates/civcraft-sim/src/sim/agents/city_choice.rs)
now rejects duplicates in own current orders and worklists (AI-04).
The general player menu and continuing an order retain their own rules.

**LAT-45.** Assignment and execution explain the conflict in batch 39.

1. `0x45f2a2–0x45f331` considers a city with +0x250 ≤1, no blocking
   growth requirement, no technology flag 2, a false water test and the
   Worker's no-alter mask 0x10 clear. It saves the city reference and
   requests state 0x14. The field is the food term in the production
   checks. The disputed water branch does not depend on its name.
2. `0x469f9b` dispatches state 0x14 to `0x464750`. After resolving the
   city and growth requirement, `0x4647ce–0x464810` requires the technology
   **or** a true result from the same water call, `0x5e7890(x,y,1)`.
   With unchanged inputs both are false, so `0x464af0` requests state 0.
   A dry city can trigger the order and immediately lose it. This does
   not prove the order impossible through a different caller.
3. When execution proceeds, `0x464816–0x464995` can reuse a destination
   or scan candidates for job 1, comparing successful path costs strictly.
   The water routine checks fresh water, adjacent irrigation and a limited
   search through a city. Tile slot +0x44 calls `0x5fa040`, testing bit 3
   of the overlay result. This tests existing irrigation.
4. Ordinary states 2–14 **decimal** dispatch to `0x4638c0(state − 2)`.
   Ordinary irrigation is state 3. Matching same-tile progress is summed
   at `0x463ad8–0x463b34`. Contributions of 4 and 6 meet a threshold of
   10. Completion clears matching progress and resets states equal to
   job + 2. State 0x14 differs from 3. Other automation transitions and
   the exact path taken after interruption remain open.

**LAT-53.** A ship and its passengers are tested separately. In the
passenger probe `0x5d3e40`, one eligible linked unit suffices. For a
different valid destination, the passenger must pass terrain and movement
checks. A foreign occupier adds amphibious ability, positive attack and
an unused attack or Blitz (`0x5d4067–0x5d40aa`). An aircraft-only carrier
has an additional city check. The unload routine `0x5d4120` filters
individual cargo and calls `0x5d4740` at `0x5d45ab` or `0x5d46ad`.
One Marine passing the probe does not entitle every infantry passenger
to attack. A ship attacking a foreign city fails the class check at
`0x5c471d`. The land-from-water test against a noncity defender in
`0x5c4620` is narrower. Undefended civilians and diplomatic permission
need their own checks.

## Trade records

Both `paths` readers found the following distinctions.

- **Listing.** `0x518f00` calls `0x50b810` at `0x519498`. Either partner
  can supply Nationalism's 0x800 flag. An existing partner bit for that
  target blocks another entry. A separate argument can bypass checks for
  existing dealings. Listing an item does not prove an export will succeed.
- **Embargo.** `0x50cdd5` sets a partner bit in Leader +0x1030 for the
  target. `0x50d341` removes that bit. `0x56aaf8–0x56ab1d` checks both
  directions between the trading nations before testing their capital link.
  If A promises B and D to embargo C, removing B leaves D's bit and still
  blocks A–C trade. This is distinct from whether B must also embargo C
  under [DIP-13](diplomacy.md#embargo-partners-dip-13).
- **Resources.** `0x50cf72 → 0x56ad30` checks availability via
  `0x56ab90`. Each side has three-byte records at Leader +0x1614,
  indexed by `32 × resource + partner`. Active records mark outgoing 0
  or incoming 1 in the second byte. Export uses a surplus byte (+0x1618)
  first, otherwise it clears domestic availability. `0x50d45b → 0x56ae10`
  clears both partners' active entries and restores domestic availability
  first, otherwise increments surplus. Exporting the sole copy leaves
  none at home until restored. The third byte's use remains unverified.

## City and combat checks

Local pair `partial-a.md` and `partial-b.md`.

- **ECO-50.** Founding (`0x4b5624`) and transfer (`0x570fa3`) require a
  nonzero road bonus. They test the owner's railroad job prerequisite
  (TFRM 4, Steam Power) and send mask 1 for road or 3 for both. Unlocking
  technology calls `0x56a680` from `0x56dbd5`, adding both to eligible
  owners' cities without a Coal or Iron check. The setter at `0x5e9810`
  calls `0x5fa430` to OR the bits. On an already railed centre, 3 OR 1
  stays 3. [lay_city_road](../../crates/civcraft-sim/src/sim/urban/cities.rs)
  instead assigns the rail flag from the new owner's knowledge.
  Separate physical retention from movement rights. Other clearing paths
  and the full capture outcome still need checking.
- **ECO-57.** At `0x571329–0x571379`, involuntary transfer with at least
  one nonhuman party halves each draft and population-rush timer, truncating
  toward zero. The human mask is `0xa74eb4`. For example, 9 and 1 become
  4 and 0. A voluntary transfer or two human parties skip the division.
  The conversion flag affects an earlier step. Propaganda is cleared
  separately at `0x571391`.
- **LEA-19.** `0x4ac5e2–0x4ac604` selects the combatants via `0x5cba10`.
  `0x4ad053` and `0x4adb60` pass the winning attacker or defender to
  `0x5cdb10`. The Army victory marker at `0x5cdb5c` does not replace the
  winner. Against a nonbarbarian, an eligible victorious member of a
  mixed Army can start the nation's first Golden Age. A different member
  winning does not inherit its sibling's flag. See `0x5cdba5–0x5cdc28`
  and Civilopedia `GCON_Golden_Age`, lines 1065–69.
- **LAT-19 Worker demand.** The production pair found `0x430664` adds
  one via `0x4395f0` when Tile +0x6c differs from −1. The assignment
  pair traced the writes. `0x4c2e68` writes the working city's ID and
  `0x4c33d4` restores −1. An unworked tile in a radius does not qualify.
  A tile assigned to city 17 records 17. The helper itself never compares
  this with the requesting city's ID.
- **LAT-19 first Settler.** `0x43288b–0x4328f7` applies when one city
  has neither a Settler nor a counted Settler order. Capitalization passes.
  Otherwise only a double-growth candidate with cultural level other than
  1 and food income ≤1 avoids this zeroing step. A level-2 Granary
  candidate with food income 1 survives, with 2 it fails. This is a
  scoring filter, separate from construction legality.
- **COM-59 and LEA-22.** Civilopedia `GCON_Barricades` lines 331–38
  explicitly stop entering ground units except the controller's own or
  those with passage. `GCON_Golden_Age` lines 1061–63 refer to citizen
  laborers. The city-centre exclusion remains the project's reading of
  that wording despite the program's inclusion. The [paired executable checks](three-passes.md) now cover both cases.

## Peace, war and healing

Local pair `diplomacy-a.md` and `diplomacy-b.md`, compared after reading
with batches 14, 31 and 35. A is the acting nation and B the other party.

**Mutual embargo (DIP-13).** One clause writes the recipient's mask.
One reader traced both offer lists at `0x43fce0–0x43fd19`, the other
the paired computer offer at `0x440d0a–0x440d97`. The two applications
reverse the parties (`0x47b031`, `0x47b05d`). In the paired case A=1
and B=3 against C=4 puts bit value 8 in A's entry for C and 2 in B's.
This agrees with the Civilopedia. A single low-level write cannot
establish that every caller supplies both clauses.

**Who broke the deal?** The paired lists at Leader +0x161c contain
each side's own timed obligations. At `0x50a4a1–0x50a4d1` the victim B
records one breach against A per affected bundle if the blame flag is
set, A owes at least one timed item and the deadline is strictly later
than the current turn. An immediate payment by A for B's future deliveries
alone fails that count test. War passes true at `0x50bed0`.
For targeted cancellation, `0x50d775–0x50d7b1` applies the same test
after an outgoing item matches. Peace in that bundle instead takes the
declaration branch at `0x50d973`, which can reach bulk cancellation.
See [DIP-06](diplomacy.md#what-attitude-affects-dip-06) for pricing.
CivCraft's `end_deal` also tests the debtor and a strict deadline.
Responsibility for every external interruption is still unverified.

**Peace dates.** The program dates peace along with other timed terms
(`0x50d53e`, `0x50d5e3`). A turn-40 treaty reaches its deadline on 60.
A qualifying breach counts on 59 and stops counting on 60. The date
alone does not declare war. At `0x43c432–0x43c4a7` an empty side can
trigger removal at equality. Two nonempty computer sides consult a
virtual decision. In the computer's review of a human partner, peace
alone can continue (`0x43c931–0x43c94f`). Cleanup with extra items skips
undoing peace at `0x43c9e7` and `0x43caa1`. Explicit undo can declare
war when both nations survive (`0x50d2bf`). One reader traced the
computer decision through `0x43b420`. Its detailed criteria and mixed
renewal outcomes still need corroboration.

**Units inside borders.** At `0x50bbe3–0x50bc12`, passage or B's
+0xdb0 entry for A ≥512 enables a scan. Both new readers identified
the comparison. Batch 31 A and B trace that field to accumulated
trespass at `0x4489df–0x448a88`. The first visible A unit on B's land
increments B's record against A once (`0x50bc18–0x50bcf7`). Hidden
nationality masks ownership. Two qualifying units still give one
increment. No movement is performed by that scan. Declarations and
war flags are recorded separately at `0x50bd18–0x50bd34`. This matches
`strikes_from_inside` in `politics/diplomacy/pacts.rs`. Whether a separate routine relocates units remains open.

**Foreign healing.** `0x5d6bc8–0x5d6bfd` checks damage and movement
or the skipped-turn flag. `0x5cd780` excludes ships on water and requires
no occupier or a friendly one. Foreign ground then needs the Army type,
a linked Army, treaty mask 2 (Right of Passage, set at `0x50cb6c`) or
Battlefield Medicine (Small Wonder 0x100, Civilopedia lines 734–44).
Peace alone fails. For an Army with 13 maximum HP, `0x5cd900` uses 12.
On open foreign land it restores 3 without passage or 4 with passage.
Battlefield Medicine raises those figures to 4 and 6 respectively.
This agrees with the field fractions in `unit/unit_recovery.rs`.
The linked-unit test alone does not establish separate healing for
every passenger. The network skip and ordinary unit base need separate checks.

## Defender sequence and map queries

Local pair `remaining-a.md` and `remaining-b.md`. The first city search,
the attack scan and the later garrison check have different criteria.

1. **Early empty-city choice (AI-06).** `0x454c8b–0x454c91` calls
   `0x44f660(1,3)`. On the same continent, a defence-role mover can
   choose an own city with no free defence-role unit. A Worker alone
   does not fill the slot. The hostile check instead looks for visible
   ground defenders with positive defence. Each group keeps its strictly
   cheapest eligible path within three turns. At `0x44f989` the own
   choice wins before the hostile one. An own city three turns away can
   beat an enemy city one turn away. CivCraft now uses
   `defender_to_empty_city` for this choice. This preserves the separate
   attacker path and the later search for garrison shortages.
2. **Sally.** See the [score and travel comparison](#spare-defenders-and-aircraft).
   For trips longer than one turn, `0x5e7d20` requires the target or
   one of its eight neighbours to belong to the mover's nation, applying
   map wrapping. An outside target beside a friendly tile therefore
   passes. This agrees with `beside_own_land`.
3. **Garrison shortage.** At `0x455564–0x455718` compare free defence
   units with city virtual slot +0x5c (`0x438d60`). The base is 2, 3 or 4
   by population tier before modifiers. The base increases for qualifying Great Wonders. A capital with
   at least three cities then multiplies the target by 3/2, dropping
   the fraction. Above cultural level 1, the number of foreign-owned
   tiles in the 20 surrounding positions can raise the minimum. Scenario
   flags can further increase it. The unit fortifies if already at
   a qualifying own city, otherwise seeks the lowest successful path cost
   below 9999 on this continent. No three-turn limit here. A city with
   two defenders and a target of three qualifies only for the later test.
4. **Exploration (AI-07).** After further Army and structure checks,
   `0x455f28–0x455fcb` requires both low bits clear in the continent entry
   at Leader +0x1600 and zero in the entry at +0x1604. The latter records
   [exhausted searches](routine-review.md#exploration). `0x44c490` counts own explorers in state 0x1a on this
   continent. With one already exploring, a second can start in peace.
   War or a planned war (`0x50ab90(1)`) caps the count at one. This
   opportunity precedes later return attempts. CivCraft's
   [run_spare_defender](../../crates/civcraft-sim/src/sim/agents/ai/city_defense.rs)
   shares the land explorer count with attackers. See the
   [persistent exploration flags](routine-review.md#exploration-reset-timing).

**Structure guards and return.** After `0x45571e` the unit can join
an Army, then consider a connected own colony with zero free defenders
(`0x455884`). Two additional structure lists use at most one and zero
respectively at `0x455a31` and `0x455bae`. Their labels remain uncertain.
After a failed exploration attempt the code tries another helper,
a wider pillage search and a city-reference scan at `0x456148`. This
last scan uses +0x1608 entries, checks own cities and can fortify on
arrival. It is separate from the initial empty-city choice.

**Detectability.** `0x5ca190` can accept an ordinary foreign unit without
a tile fog test. Invisible units follow additional checks. A transported
unit can inherit its carrier's result. Thus a qualifying ordinary bomber
outside current sight can still count toward LAT-47. This helper alone
cannot establish that every AI decision ignores fog.

**Main sea.** On the recomputation path, `0x5e814a` resets Map +0x150.
`0x5fb590` sorts by descending component class, then descending tile
count. `0x5e852e` selects the first class-zero component when the stored
index is −1. `0x439450` reads the result. This is consistent with the
largest sea after land regions. With two land regions and water regions
of 200 and 10 tiles, the first water region has index 2. The 75-tile
transport gate is separate. Equal-size order and preservation of a
previous designation require care. CivCraft's `main_sea_beside` breaks
size ties by lower sea label.
