# Explore movement, diplomatic refusals and Turnless synchronization

This follow-up to [routes, prices and timers](routes-prices-and-timers.md)
uses the Steam Conquests executable identified in the
[research guide](../CIV3_EXE_RESEARCH.md), SHA-256
`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`.
Three readers worked independently. A and B traced movement, B and C
traced refusals, and C and A traced synchronization. We checked dispatch
tables against the PE bytes. Addresses, message IDs and flags below are
hexadecimal. Times and worked examples are decimal. These are static
predictions with CivCraft regressions. No original client was run.

## Explore movement

AI-07 and LAT-19 use `agents/exploration/{occupancy,routes,targets}.rs`
under `crates/civcraft-sim/src/sim`. The changes apply to Explore searches
and saved directions. Other orders still use their own movement checks.

* 57A1B0 takes a city first. Scan units in order for the first detected
  nonzero owner. Keep zero as a fallback, then try a structure and camp
  if no unit qualified. At 536E90 a foreign Privateer appears as zero
  to a normal viewer. A visible escort later in the stack can therefore
  decide the result. 579CC0 requires positive attack or defense.
* 5CA190 checks ownership and follows a transport before testing
  invisibility. Cargo aboard an undetected submarine stays hidden.
  5CB230 supplies a member type for a uniform Army. Detector ability 16
  requires an observer of the viewing nation in offsets 1 through 24
  with sight at 5C8AD0. The candidate scan with viewer −1 is distinct
  from this check. CivCraft uses its own lookout and visibility data.
* 58C1D9, 58C349 and 58C8B0 distinguish manual human routes from
  automation. In known fog the manual path checks cities, sites and
  camps, ignoring unseen mobile occupants. Automated routes check
  detected occupants. Entering a hostile tile on an attack route
  requires attack strength. Continuing through one also requires
  no detected defender in its domain. 4691E0 permits war plans for
  the destination check only. Ordinary Explore cannot do this.
* 58C72A uses any same-domain defender for cover, even when the
  explorer cannot detect that defender. Without cover, 44B760 checks
  armed neighbors in offsets 1 through 8, or 1 through 48 for workers,
  in the same region. Settlers and hidden-nationality units also fear
  foreign units at peace. A human direction pop at 5C1CA2 uses flag
  80000000, skipping source, knowledge, danger and remaining-cost checks.
* 58CAA3 calls 5DBB50 without transport transfer. Air and own cities
  bypass the terrain gate. A sea crossing in directions 2, 4, 6 or 8
  needs a wet flank on at least one side after wrapping. Both road
  endpoints can open restricted land to wheels. River and ownership
  checks still matter for pricing. At 58D0BC a hostile barricade uses
  actual movement left at search start times the road rate, then caps
  that result at the node allowance. With two campaign fragments left,
  rate three and a later allowance of twelve, the cost is six.

Tests in `agents/exploration/tests.rs` cover the zero fallback, cargo,
fog, automation, a wheeled Army and the barricade calculation.
Scenario team and detection overrides, private snapshots of remembered
camps and arbitrary impassable terrain flags lack exact equivalents.
Known sites use current state. Glacier retains CivCraft's terrain rule.

## Diplomatic refusals

DIP-06 through DIP-12 use `politics/diplomacy/{table,worth,deals}.rs`.
520EA6 asks 442CD0 to evaluate the proposal from the other leader's seat.

1. 44363B returns 28 for invalid terms, including unavailable exports
   or illegal treaties. 443651 also rejects matching payment types on
   both lists except for the distinct local human negotiating offline.
2. Without a peace settlement, the other leader must be receiving a
   continuing promise and giving up immediate value for credit to matter.
   443696 multiplies the total asking price by one plus four times the
   selected breach count. A direct victim refuses at 443703 with 2A
   even before city restrictions at 44371D or the normal price bands.
3. 44376F accepts sufficient value. Only a severe shortfall (at most
   half price) reaches 4437B8. Check either list for mutual protection
   or a military alliance (2C), then passage (2B), then exposed credit
   (2A). Each needs a qualifying record. Otherwise retain 27. The
   alliance writes at 442E1F and 44326A refer to the same flag as
   protection after accounting for the three stack pushes.
4. For example, one reported breach raises a price of 20 to 100.
   A promise worth 18 can then draw a specific refusal. A pure
   immediate exchange never triggers the credit check.

50AD20, 50ADE0 and 50AEA0 exclude the breaker and living enemies of
the judge. The judge must know the victim or be the victim. Ordinary
breach counts prefer the judge on ties. For military and passage
offenses the judge's count is quadrupled and the earliest slot wins
ties. Thus four offenses against seat one tie one against judge two,
and seat one supplies the name.

5213BD groups 28 and higher as total rejection for the adviser.
51F230 and 51AA50 distinguish the leader's direct and informed lines.
`DealVerdict` carries the victim through the client response and
the speech substitution for CIVNAME5. Tests cover precedence, ties,
credit exposure and naming. Demand defiance (29 via 442C80), automatic
AI proposals and custom treaty policy remain separate.

## Turnless synchronization

COM-55 and LAT-42 use `turnless.rs` and `turnless/sync.rs`.
The optional peer session starts after the caller establishes the roster.

* 46A670 counts 09 arrivals against 9B2CB8. The host and clients
  (46B596) send a tick-zero 0A sample from 626440 with bound 1024.
  471F60 seeds the timers. Startup increments the network tick T to
  one with zero ordinary advances. 46B728 records readiness, sample
  and arrival time. 471A60 compares connected samples on that row.
  Equal draws alone cannot prove equal world state.
* 471180 checks mapped participants 1 through 8 at row (T + 98) mod
  100. 46B4CF gates event dispatch. 46B91C lets the clock advance
  twice during startup without all peers. At T = 3, row one must be
  ready. After more than four ordinary advances, a missing peer is
  lagging strictly more than 5000 ms after its T − 3 arrival.
  No timeout substitutes for readiness. 46B94A clears T − 10.
  46B9BE samples T before 46BBC4 advances once, even after a long wait.
* 471630 scans backward from (T + 5) mod 100 for the host's latest
  ready row. 4716A4 adds the row to floor(T / 100). At T = 123,
  row 23 gives 24. Both readers confirmed the quotient is added
  directly. An ahead sender gets +10 ms at minimum speed or a −10
  broadcast followed by +20 targeted. A behind sender triggers −10
  broadcast then +10 local. Otherwise a period above minimum drops
  by 10 after more than eight ticks without adjustment. 46B7AE
  clamps each 1D separately to 50–500 ms and restamps the tick.
* 47BC50 toggles pause immediately. 46B4C1 stops dispatch and
  advancement, leaving the last step timestamp intact. Immediate
  messages continue. 479202 sends interval 5A for T + 2 (47E7A0,
  4720C0). 47922F requeues the world at the old interval. Connected
  replicas compute the same delayed update locally. Saves with this
  pending event need a reader that recognizes the new interval variant.
  Existing 0x4D saves still load. Standalone
  timing retains its existing API.
* 4A1895 and 49D692 promote a host without directly resetting timers.
  A mismatch at 471B4B instead blocks progress. Message 54 at 47BF7D
  reloads a transferred save via 46AE20 and 5A0490. Original load
  59E5B3 rewinds T by up to five. 47951B requeues spent units on
  the loaded-game branch. CivCraft keeps its saved deadlines and
  starts a fresh peer clock without replaying those load operations.

### Using the peer API

Start Turnless or load the same campaign on each replica. Call
`connect_turnless_peers(local, host, peers)` with distinct slots 1–8
including local and host. Route `take_turnless_outbox()` in order,
calling `receive_turnless(sender, message)` for each recipient. A
missing recipient means every other participant. Supply elapsed
milliseconds to `poll_turnless` even during waits. Read
`turnless_sync_status` for lag, period, pause and mismatch. Apply
an agreed `change_turnless_host` on all peers. On divergence discard
in-flight traffic, reload the same authoritative campaign everywhere
and reconnect. Session rows, timestamps and messages stay out of saves.

Two-replica tests exercise startup, blocked deadlines, late arrivals,
pause, mismatch, host change, expiry, interval delivery and tick 100.
The save test checks reconnection. This interface assumes reliable
ordered delivery and identical gameplay commands on each replica.
The simulation dispatches due events on the elapsed poll. It keeps
absolute sample ticks and rejects expired duplicates, with an arrival
window from T − 10 through T + 5. This is a CivCraft guard against
reusing a ring entry.

It supplies no lobby, socket transport, original packet codec,
command replication, lag dialog or automatic snapshot transfer.
CivCraft applies local delivery immediately and uses explicit pause
state. At 47E830 target −2 means local, but a build-specific ID check
at 47E8D2 can suppress delivery. Loopback ordering remains unverified.
