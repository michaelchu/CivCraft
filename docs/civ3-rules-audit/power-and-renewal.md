# Power, upgrade cargo, diplomatic renewal and exploration

This 2026-12-17 review updates four open parts of the [follow-up](follow-up.md).
Each question had two separate static readings of the [verified Steam
Conquests 1.22 executable](../CIV3_EXE_RESEARCH.md). Addresses are hexadecimal
virtual addresses. Local reports are `june-power-{left,right}.md` and
`june-treaty-{left,right}.md` in `../civ3-evidence`. Examples are branch
predictions checked against CivCraft. There was no run of the original game.
Paths below start at `crates/civcraft-sim/src/sim`.

## LAT-42 power

Both callers of 443d70 (4fe57b and 4ff4fb) follow trade refresh 58abd0
and precede the calendar increment. In `turn.rs` take one snapshot after
world processing and before advancing the clock. Store it with the turn's
score. War valuation, attitude and rank use the latest history entry.
Before the first entry CivCraft evaluates the current world on demand.

For each living nonbarbarian civilization, `politics/score.rs` computes

```
1 + 200*C + gold/(C+1) + 10*C*T + max(0,I)
+ sum over cities (20*strategic types + 10*luxury types)
+ sum over units (20*b/B + 40*a/A + 40*d/D + 100*nuclear)
```

- 443ec1–443f48 uses city count C, ordinary advances T (56da78,
  separate from future advances at 56da31) and cached culture income I.
  502590 refreshes income from cities during production. Catastrophic
  corruption skips the reset, so Anarchy keeps the last income.
- 443f50–44400a calls 4b4e10. Cities on the capital network use retained
  domestic types and imports. Other cities use their local network.
  A second deposit of the same type adds nothing to the same city.
- 443d70–443ec1 and 444010–444141 group active units by land, sea and
  air. Each maximum starts at one. Truncate bombard, attack and defense
  separately, then add the nuclear ability bonus. Passengers count.
  Two Horsemen with 0/2/1 against 1/3/2 add 92 even with a Battleship
  elsewhere. Two cities with 101 gold, three advances and seven income
  start at 501 before resources and units.
- 444143–444185 skips wonders with mask 4 at improvement +f0. The
  remaining +200 branch requires a mapped city, but the only ordinary
  writers of the map (4b41c3 and 4b47ed) require that same mask set.
  Small wonders have a separate table. No standard building bonus follows.
- 4441a9–444236 takes the first strictly highest positive score. Lower
  slots win ties. CivCraft uses place one for the winner and wider sums
  saturated to the nonnegative signed 32-bit range. Corrupt mappings,
  overflow, alternate interturn paths and scenario-only abilities are
  outside this check.

## UNT-11 upgrade cargo

Single and batch commands reach 5d0670 with 10000100. They need movement
remaining. At 5cf1c0 a valid Army parent blocks the upgrade. Other parents
do not bypass the usual city, training, target, resource and price checks.

The replacement starts detached (5ca5bb). At 5cf444–4d5 the game visits
direct children in ascending slot order. Disembarking with the sentinel
at 5d481c clears the parent and state at the same coordinates. Successful
5d4970 checks restore the parent and start fortification. A passenger that
cannot reboard stays idle on that tile. There is no adjacent tile search.

`unit/upgrades.rs` keeps CivCraft's stable IDs. It empties the old hold
before testing the replacement's capacity. The smaller-hold regression
uses a synthetic reverse upgrade to check slot order independently of
boarding order. The passenger test checks movement, Army exclusion,
group quotes and detachment. Original slot reuse after deletion, selection
in every UI and allocation failure are outside this check.

## DIP-06 renewal

Timed headers are dated current turn plus 20 at 50d4d0. The expiry pass
at 43c432 checks for either empty side **on the exact date** before
checking player control. At or after expiry the remaining tests apply.
Keeping terms leaves the date unchanged, so later turns may reconsider.

| Case | Decision in the represented rules |
| --- | --- |
| Two computers | 43b420 checks the partner's items first. End an alliance, an embargo against a target we are not fighting, or an import for which we have a retained domestic copy. End our export if no usable source remains. Two gold streams alone continue. |
| Mutual Protection | Subtype 1 uses treaty bit 1 (50d2cb, 50b5e4). End if the partner fights a third party we do not fight, or we have neither a war nor a plan (50ab90). Passage is subtype 2. |
| Computer reviewing a human partner | 43c71d–43c993 keeps accepted terms with Always Renegotiate off. Select at most one reopening per partner in this scan. CivCraft evaluates the ongoing terms with the old bundle temporarily removed. Rejection ends it with a notice. |
| Peace alone | 43c931 leaves a single peace item per side intact. CivCraft stores plain peace as a pact. |
| Peace with ongoing items against a human | 43c995–43cc96 removes the other terms without reversing peace. Message 6 offers peace alone. Accepting retains peace without old payments. Confirming refusal or exit breaks peace. |

The resource table at leader +1614 indexes a three-byte record by type
and source. 56ad30 consumes a spare or clears the domestic record, writes
(1,0) for an outgoing shipment and (1,1) for its recipient. 56ae10 reverses
this. 58bd83 assigns a local copy before extras. 56a7c0 tests the domestic
entry and 56a7f0 accepts any active source with both bytes set. A sole
exported copy with no import passes neither test. CivCraft retains its
ordinary one-copy reserve when making trades.

Message 6 sets the war-negotiation flag at 510b43. Applying peace clears
it at 520cc3. Closing while still armed at 517978–517a15 reaches 50d250
and war at 50d2bf. CivCraft asks for confirmation before refusal or exit.
Dismissing an audience request cannot declare war. Explicit cancellation
matching an item in a peace bundle separately reaches 50d968. Loss of
backing for a resource calls that cancellation path at 58b73e–78b.
The exporter declares war even if the receiver processes the loss first.
This finding does not establish the same outcome for missed gold.

See `politics/diplomacy/deals/expiry.rs`, `renew_peace.rs` and their tests.
CivCraft's classic AI stands for the computer here. The original preference
toggle, rejected nonpeace dialog, network message queues,
simultaneous failures and every original button mapping remain outside
this implementation. CivCraft uses its own valuation and group pact checks.

The [counteroffer follow-up](targets-counters-and-turns.md#counteroffers)
distinguishes the ordinary price question from the renewal response.

## AI-07 and LAT-19 exploration

44c490 counts living units by owner, current tile region and exact Explore
state 1a, even when out of movement. At 453db2, 455f76 and 45b95f the
limit is two, or one with an active war or plan. Dedicated exploration
at 4578cc bypasses that quota. When the region is already exhausted,
457905–457913 disbands the dedicated unit in a city. A freshly failed
search skips that branch.

453df0, 455fb2, 4578df and 45b99b clear the escort assignment, set Explore
and dispatch immediately via 469e90 to 466820. A healable wound costs
movement but keeps the order. An unhealable AI wound or an offensive or
defensive unit needed on its continent can clear it. At 466944 the
44b760 scan checks eight adjacent tiles in the same region. 579ff0
accepts even a civilian, skips barbarians and foreign hidden nationality,
and checks stealth detection through 5ca190. The first eligible foreign
occupant interrupts at war, or even in peace for a hidden-nationality
explorer. This clears the order without exhausting the region. Boarding
and replacement also clear active orders. A failed step clears
the order. Only failure to find a destination sets the region bits at
467a6a. [Region exhaustion and resets](routine-review.md#exploration-reset-timing)
remain separate from unit membership.

`agents/exploration.rs` tracks active AI orders by unit ID. Dispatch,
attackers, spare defenders, warships and production consult current orders.
Human non-worker automation still denotes Explore. The [target selection follow-up](targets-counters-and-turns.md#exploration-targets)
replaces the earlier frontier score. Route costs and role assignment
can still change the path taken.

## Campaign compatibility

Format 0x4C appends live explorer IDs, cached culture income and IDs of
deals signed with peace to the 0x4B payload. Tests check round trips,
old prefixes and rejection of truncation. Earlier saves have no such
markers. They start empty with zero cached income. Existing power history
is preserved until the next snapshot replaces its use for decisions.
An old deal cannot be identified retrospectively as mixed peace.
