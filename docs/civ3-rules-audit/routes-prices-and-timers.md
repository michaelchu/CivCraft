# Explore routes, diplomatic prices and Turnless timers

2026-12-17. This extends [target selection, quotes and turn order](targets-counters-and-turns.md).
Three readers independently traced the installed Steam Conquests 1.22
executable. A and B read Explore, B and C read diplomacy, C and A read
Turnless. A and C also checked very long routes and radar coverage.
The parent checked the timer arithmetic, dispatch table, city and income
calls, verdict branches and stack limit. Local notes are in
`../civ3-evidence/timers-{a,b,c}.md`. Addresses are hexadecimal virtual
addresses. SHA-256 is
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
These are static findings from the disassembly and executable data.
Examples describe predicted results and CivCraft tests. No original
game was run. Paths below start at `crates/civcraft-sim/src/sim`.

## Explore routes

**AI-07 and LAT-19.** A nearby score and a distant cheapest route
both consult 58D270. Searching each goal from scratch changes the
answer on ties. In `agents/exploration/routes.rs` and `targets.rs`
a pass keeps its open queue and previous costs across candidate tiles.

- 58D491–58D508 checks the start, unit, owner and flags, ignoring
  bit 100h (write directions). The destination is absent from this key.
  Pending estimates survive a change of destination. 58D608–58D6F6
  closes and expands even the goal before stopping. A closed tile stays
  closed. 58DA65 accepts only a cheaper replacement. 58DD9E inserts
  after equal estimates. Table 68D620 gives NE, SE, SW, NW, E, S, W, N.
- 58C080 checks both ends of a step. People need known terrain at both.
  Computer routes can cross unknown terrain. Land Explore uses 21h.
  Bit 20h bars entry into foreign territory without passage from an
  accessible tile. Ships use 01h. Attack and camp searches use 81h
  and A1h. A defended hostile position cannot serve as a shortcut.
  For a defenseless unit, 58C72A checks armed threats through 44B760
  unless there is a covering defender. The scan includes barbarians.
- 58CDEE–58CF97 requires usable links at both ends and a bridge for
  rivers. Rail costs zero, roads one fragment. 58D259 limits cost to
  remaining movement, and 58D847 restores a full allowance at zero.
  One fragment left on a six-fragment hill costs one. A ship may
  cross unsafe water only if the step leaves movement. It cannot
  choose that tile as its goal (58D1CD, 58D234, 58D344).
- 58D852–58DA9A adds 65536 times movement, then 1 for home, 2 for
  neutral or passage, 3 otherwise. Computer routes add the truncated
  fifth of 100 plus the final river bonus less terrain and site defense,
  clamped to 0–40. Offensive roles also add a quarter of the same-type
  crowd. 579989 adds 25 defense for the owner's radar coverage bit
  at tile +D4. The `radt` tag at 74C698, placement at 5EAE05 and
  overlap checks at 5EB147 confirm one bonus within two steps.
  On ordinary ground the bonus reduces the route penalty by five.
- 58DA9D–58DC55 adds wrapped distance shifted left 16 for land,
  distance times movement fragments shifted left 16 for ordinary
  ships, and unshifted distance for usable rail. 58DEAB returns
  accumulated cost shifted right 16 to the target comparison.

**Retained directions.** 58DFAB–58DFF8 and 5C1B80 store the tail
in reverse. 5C1BE0 consumes it before another search. People recheck
the next step. At 257 steps the direct move and 256 saved directions
fit. For 258 steps the 257th push drops step 258 and the direct result
repeats the new top. The sequence starts 2, 2, 3 and ends at 257.
The full route price was already computed. Cancellation, transfer,
boarding, replacement and removal discard directions.

The [movement follow-up](movement-refusals-and-sync.md#explore-movement)
covers mixed stacks, detection, threats and terrain exceptions.
Scenario visibility overrides and remembered sites still limit replay.
Victory-location goals still lack a scenario table.

## Diplomatic valuations

**DIP-06 through DIP-12.** The player negotiation screen now uses
`politics/diplomacy/table.rs` for ordinary offers and counteroffer
balances. 442CD0 and its tables at 4438C8 and 4438F4 value each item
for its recipient. See the [item calculations](diplomacy.md#technology-valuation-dip-07-vil-04)
for the technology formula and stock BIQ checks. The computer compares incoming value to its adjusted
outgoing price. Proactive computer policy still chooses its own offers
and rechecks those terms on acceptance. Custom vassalage remains separate.

| Item | Reading |
| --- | --- |
| Peace, protection, passage, alliance, embargo | 43AC30, 43A1E0, 43A2E0, 43A540, 43A840. Peace bypasses ordinary markup. |
| Map and contact | 44B4B0 counts a world map once, including territory. 43A130 values introductions for the recipient. |
| Strategic and luxury goods | 43D150 and 43D360 use the buyer. Export availability is checked separately. |
| Gold | Cash counts at face value. 442F60 and 4434C6 count 18 per gold per turn. A computer reserves city count plus one from income. Incoming promises are capped for pricing. Unaffordable outgoing promises fail. Signing requires legal amounts. |
| Technology | 44306F checks incoming eligibility through 439B20. Bit 80000h blocks it and either flavor score below 25 blocks it. The stock TECH records have no such flag or flavor mask, as checked by `scripts/civ3_advance_values.py`. Both directions use the recipient's 44AB10 trade value. |
| City and worker | Both sides' values are added at 443099/44356A and 4430CC/44359D. CivCraft already had the individual 43A940 and 43AB20 values. |

A size-three city with two citizens of one nation, one of the other,
one luxury and no qualifying improvements yields
`2 × (10 × (9 + 4) + 100) + 2 × (10 × (9 + 1) + 100) = 860`
when both nations have fewer than twice their effective optimal city
count. 44371D still restricts transfer. In peace talks one side must
offer only peace. Outside peace talks the computer cannot give up
positive value in a city exchange.

50C9D0 counts agreements, resources and recurring gold as ongoing.
44361F and 443632 adjust the total and ongoing cost separately using
43A000. With `b = (aggression + 2) × difficulty`, the percentage is
100 + b plus the truncated quotient of b times attitude divided by
the map attitude limit. Double the attitude term before division when
positive. 44369E checks for any incoming ongoing value against positive
immediate outgoing cost. A pure gift of four gold per turn is worth
72 even from an untrustworthy nation. Asking for one immediate gold
can trigger rejection by the victim. Otherwise the strongest qualifying
witness multiplies the price by one plus four times the breach count.

44376F and 5213BD distinguish the following responses at a price of 80.

| Incoming value | Response |
| --- | --- |
| 80 or more | Accept |
| 71–79 | Weak rejection |
| 41–70 | Neutral rejection |
| 40 or less | Strong rejection |

The adviser groups [special refusals](movement-refusals-and-sync.md#diplomatic-refusals)
as total rejections. The leader distinguishes direct breaches from
reports about another victim. Randomized pricing and nonstock flavor
matrices remain outside this check.

## Turnless timers

**COM-55 and LAT-42.** The earlier world-only reading missed a separate
city event. 56CE09 skips the normal 56C120 city loop in Turnless.
The event queue drives cities, individual units and the world separately.

`scenario::TurnlessSpeed` and `Simulation::start_turnless` initialize the
queue. Call `poll_turnless(elapsed_ms)` with elapsed time since the last
poll. `pause_turnless`, `adjust_turnless_tick` and `stop_turnless` control
it. While active it owns the calendar. Manual round calls cannot advance
it twice. A standalone `simulate_turn_with_mode(InterturnMode::Turnless)`
runs only the world event.

- 46AAE4 initializes a 50 ms tick. 46B7AE adds a synchronization
  adjustment and clamps the result to 50–500 ms. 46B4C1 checks pause.
  46B932 and 46BBC4 advance at most one tick per poll, even after a stall.
- 5A17EC and 5F1F1D initialize GAME timing coefficients 24, 3, 1.
  4720F0 finds the largest city count and largest count of state-zero
  units separately across seats. Spent units still count when idle.
  4796D0 computes `B = 24 + 3 × maxCities + maxIdleUnits`.
  For two cities and five idle units, normal is 35 ticks, slow is 70,
  fast is `3 × floor(35 / 4) = 24`. The host sends recalculated timing
  at 479202. 47922F schedules the world before message 5A updates the
  interval at 472E88. Existing deadlines keep their original ticks.
- 471F60 seeds human events. 4889A0 orders by tick, numeric key and
  message type. 472250 returns false, so a new event need not replace
  an existing one. 488BC0 skips expired entries. 473030 dispatches them.

| Message | Key | Effect |
| --- | ---: | --- |
| 0E | unit ID | 47988B schedules on movement exhaustion. 4723C8 refreshes a live unit and reschedules if still wounded. |
| 11 | 10000 + unit ID | 479E70 refreshes an activity. A manual idle unit changes to 0E. Others continue as activities. |
| 2E | 50000 + city ID | 4727C9 runs 4C5F60 for one city, then requeues it. Growth, production and city timers belong here. |
| 0C | 999999 | 47940E refreshes barbarians. 4794B4 runs national accounting, then trade, power and calendar. No bulk human refill. |

56CBF8 calls 56C230 to post science and treasury once per city, before
56E370 handles research. The world event uses CivCraft city forecasts
in place of the original cached yields. Tests check that a city and
world due together advance the draft timer once, and that a newly
ordered fighter can remain spent across the world boundary.

The [peer session](movement-refusals-and-sync.md#turnless-synchronization)
handles timing adjustments and readiness. The caller supplies elapsed
time and message delivery. Stock excludes computer players
from Turnless setup (`script.txt` MP_NO_AI_IN_TURNLESS). Only human seats
get individual timers here. CivCraft uses its own activity and command
states. The combat partner check at +248, group marker +1E8, conditional
47951B scan, untimed sentinel and scenario overrides are not simulated
as separate network states. Simultaneous actions resolve synchronously.

## Campaign compatibility

Format 0x4D keeps the 0x4C payload as a prefix and appends the direction
stacks and optional clock, including pending events and partial tick
time. Older saves start without either. Tests exercise older prefixes,
invalid directions, truncation and partially elapsed timing.
The eight-turn deterministic opening now follows the revised search
order, which also changes its legacy encoding checksums.
