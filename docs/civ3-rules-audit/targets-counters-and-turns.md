# Exploration targets, counteroffers and alternate turns

**Update.** The [route, valuation and timer traces](routes-prices-and-timers.md)
extend all three sections below and correct the Turnless city boundary.

2026-12-17. This continues the [power and renewal review](power-and-renewal.md).
Three independent readers paired A/B for exploration, B/C for bargaining
and C/A for interturns. Local notes are `../civ3-evidence/targets-{a,b,c}.md`.
The addresses below are hexadecimal virtual addresses from the
[verified Steam Conquests 1.22 binary](../CIV3_EXE_RESEARCH.md#setup).
Its SHA-256 is `55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
These are static reads including executable tables and strings. The examples
are predictions and CivCraft regression cases. No original game was run.
Simulation paths start at `crates/civcraft-sim/src/sim`.

## Exploration targets

**AI-07 and LAT-19.** The live order and [region exhaustion](routine-review.md#exploration-reset-timing)
remain distinct. `agents/exploration/targets.rs` replaces the previous
distance-discounted frontier score. Human Explore and computer Explore
share the terrain search. Only a computer land attacker uses the earlier
combat and garrison checks.

### Before the frontier search

- 466a13–466b03 counts eligible units on the city tile, including the
  explorer. With positive defense, a defensive unit stays if there is at
  most one free defender. For other roles the cutoff is two for twice
  the defenders plus offensive and artillery units. 5b4350 case 3 tests
  strategy and excludes passengers and assigned escorts.
- 466b09–466b8e checks victory locations when enabled (44fd70, 18 turns),
  cities (44f660, 12) and colonies (44f9e0, 6). Within each class take
  the first strictly cheapest eligible route below 9999 on the same
  landmass. 5b4350 case 6 excludes a target with a detectable land
  defender. 4691e0 allows war or a plan for cities and colonies, plus
  the hidden-nationality exception unless the actor is Gracious. Thus
  an undefended city ten turns away precedes a nearer colony.
- 450d10 then checks for a Settler to escort for eligible offensive
  and defensive units. 466b94–466d62 scans offsets 1–80 for the first
  eligible certain win (1024) this turn. This check excludes planned
  wars alone. 466d68–466fbe instead maximizes the camp score within four
  turns with minimum `256 + 8 * effective aggression` (5446f0). Equal
  scores keep the earlier candidate.

### Choosing a destination

466fc8–467539 visits native offsets 1–48 in order. Wrap, reject off-map
positions, require the selected region, a known empty tile (57a1b0) and
neutral or own territory. Ships also check safe water depth. A ship in
port uses its associated sea. For each eligible candidate add the following.

| Contribution | Points |
| --- | ---: |
| Hut on the destination for a land unit | 256 |
| Each adjacent hut for a land unit | 32 |
| Each adjacent in-bounds unknown tile | 1 |

Only a positive subtotal consumes a draw from 626440(4), adding 0–3.
Add one for hills or two for mountains, four for land beside water
(including lakes, 5e79b0), and 16 for offsets 1–8 or 8 for offsets 9–24.
A flat inland neighbor with three unknown neighbors and draw two scores
21. Only a strict improvement gets a route check. Its route must fit
the remaining movement. A rejected route still consumed the draw.

4675b1–467a32 falls back to ascending packed map order. Apply the same
eligibility checks and require an unknown offset 1–24 with the corresponding
tile sight bit at +68 (5e59d3–5e64ba). Choose the first strictly cheapest
reachable route below 9999. A hut alone cannot qualify for this fallback.
Tests in `agents/exploration/tests.rs` cover occupancy, foreign borders,
scoring, map ties, city priority and a thin garrison.

**Limits.** The executable can resume a queued direction at 4669a8.
CivCraft now [stores directions and reuses the open queue](routes-prices-and-timers.md#explore-routes).
Mixed-owner garrisons and escort assignments may differ. Victory-location scenarios have no equivalent target table
here. The fallback uses CivCraft terrain sight without radar.

## Counteroffers

**Diplomacy.** The form and price calculation are separate. 51ff2d–5200e4
offers a price question in either direction with one populated side.
When both sides are populated the question is limited to agreements,
alliances and embargoes (kinds 0–2). 511b09 can return willingness without
changing the draft. Plain wartime peace has a separate path at 511b9f.
5119fe, 511bdb and 511c59 reach 43d920. Success stages a proposal (message
C), failure displays D. Neither applies a trade immediately.

**Renewal is different.** Message 6 sets +eac to 2 at 510e33. The
response table at 52066c leads to 520124. 520211 adds accept and reject
and 520299 skips USERCOUNTER. Closing is also possible. The client drops
stale draft edits, hides price and edit controls and retains the existing
[war confirmation](power-and-renewal.md#dip-06-renewal).

### Pricing the proposed exchange

`politics/diplomacy/deals/counter.rs` uses the existing clause values
and trading permissions. A zero balance or prohibited negotiation cannot
generate a new quote. 43da94–43db10 asks a person to cover a deficit D
plus truncated D/10. In reverse, find the largest cost whose marked-up
price still fits the advantage, then subtract its truncated tenth.

| Order | Fill rule |
| --- | --- |
| 43db3a | Up to two eligible strategic or luxury resources in GOOD order |
| 43dc07 | Single highest eligible contact |
| 43dd0c | Up to two advances in BIQ order |
| 43de11 | One map, subtype zero before one |
| 43de9a–43df09 | Lump gold, then gold per turn |

Replace the lower of two slots only on strict improvement. Stop as soon
as the pair suffices. A reverse offer cannot overshoot its budget. Respect
promise history and existing items. Gold alone on the other side cannot
be met with gold, even on a different payment schedule.

43c180 caps immediate gold at treasury and a 20-turn stream at 20 times
available income. Computers reserve city count plus one from income.
When asking, inflate the stream total to the least integer whose truncated
90% covers the gap. Above 25 round requests up to tens within the cap.
Reverse amounts above 20 round down. 43e060 converts to per-turn gold by
ceiling for requests and floor in reverse. With a deficit of 100 and
40 cash, target 110 leaves 70. A gross 78 rounds to 80, or 4 per turn.
Tests check this calculation, replacement order, both directions, a
gold-only request and stale renewal drafts.

### Acceptance

An unchanged generated quote enables reply 35 through +ee9 (511a41,
511c9c). 5116c6–51170a calls 520a10 directly. Editing the terms takes
the ordinary proposal path, where 520ea6 checks the leader's answer
again before commitment at 521351.

CivCraft keeps the original inquiry while the quote is displayed.
`Command::AcceptCounter` regenerates the quote from current state, checks
the terms and legality, then executes the exchange without another
willingness test. Editing returns to the ordinary proposal path. Tests
cover altered, stale and replayed quotes and reversed seat order.

The [442CD0 review](routes-prices-and-timers.md#diplomatic-valuations)
covers player offers, price calculations and verdict thresholds.
Network messages and individual refusal lines remain separate.

## Alternate turns

**COM-55 and LAT-42.** 49bcf0–49bd31 selects literal names at 6a210c,
6a20f8 and 6a26d4. Network mode 9b2a80 value 2 means Turnless, zero
means Simultaneous Moves and the remaining branch is Turn Based.
47e9b0 tests network participation separately. Offline multiplayer uses
a75189 and play by email also sets a74fac.

The scenario facade exposes `InterturnMode` and
`Simulation::simulate_turn_with_mode`. Pass the mode on each call. This
models a completed round or world tick after the caller supplies actions.
It does not create a network session or persist a new game setting.

| Mode | Movement and production boundary |
| --- | --- |
| Local | 4ff135 refills a person before the interactive loop at 4ff14b. A new human patrol has no movement for the intervening computer moves. |
| Hotseat | 4fe8c0 walks active humans in ascending order. 4ff412 skips their cities. 4ff074 handles their production before their own refresh. |
| PlayByEmail | The offline production rule also applies. 4ff150–4ff23a selects the next person and can start the interturn on wrap. The descending loop admits PBEM seats. |
| NetworkTurnBased and SimultaneousMoves | 4792fc–479404 refreshes valid human units before the shared computer pass. Human production belongs in the shared pass. |
| Turnless | 47940e–47950a refreshes barbarian units and runs national accounting. Message 2E processes individual human cities. There is no bulk refresh for human fighters or regular computer move pass on this world tick. |

4ff2c1–4ff3cf visits computers in descending slot order with barbarians
last. 56d350 updates each owner's units before its two 44ba90 calls.
5d5c9e requires an air unit, patrol state F and movement remaining.
A miss continues the scan. A hit spends the interceptor's movement
and clears the patrol before the network split at 5d5fb6. Refilling
movement alone does not restore a consumed order.

Production runs in ascending stock order. Both completed paths reach
443d00, rotating both computer trade loops by the current turn before
filtering inactive seats, humans, self and missing contacts (441120).
4411a0 skips war. CivCraft schedules classic computer pairs here and
retains its offer cadence, valuation and custom agent policy. It uses
zero-based seats and subtracts one from its one-based playable turn.
Trade refresh 58abd0 precedes power 443d70 at 4ff4fb or 4fe57b, then
542ab0 and the clock increment. An abort can skip this tail.

**Limits.** The local client keeps its existing calendar boundary for
computer planning. The alternate schedules are callable from simulations.
The [Turnless clock](routes-prices-and-timers.md#turnless-timers) schedules units,
cities and the world. Packet delivery, PBEM files, interactive handoffs,
interrupted rounds and victory ties remain outside this implementation. Tests in
`turn.rs` check one history entry per completed tick, human production
relative to power and patrol readiness before computer actions. The
`proactive-trade` scenario checks that computer allies defer a cash
purchase until the shared trade pass.
