# Handoff: matching Civ III

Updated 2026-12-17. The rules inventory and decisions are in
[`CIV3_RULES_AUDIT.md`](CIV3_RULES_AUDIT.md).

## What the owner decided

- The goal is to match Civ III wherever the evidence is definite (the program,
  `conquests.biq`, the Civilopedia), even over earlier owner decisions. Say which
  ones a change replaces.
- The Civilopedia outranks the program. A rule read only from the program needs
  two independent readings that agree. If the evidence is unclear, leave our rule
  alone and report it.
- Add nothing that Civ III does not have. Custom systems (espionage,
  vassals) stay.
- Run Rust checks and tests. The owner deferred standalone comparisons,
  simulations and visual checks for this pass.
- Open one game window at a time. Many at once crashed the Mac twice. Use headless
  runs for everything else.
- Use subagents in parallel where it helps, at most three builders at a time.
- Keep commits to your own files. Do not stash, reset or switch branches in `app`.

## Current state

All nine areas have audit entries. See the [research queue](CIV3_RULES_AUDIT.md#next-areas)
for open questions, including qualifications to rows already marked built. Keep `../civ3-evidence` outside Git. Verify both installed
BIQ extracts with `scripts/civ3_biq_extract.py` and
`scripts/civ3_advance_values.py` using the BIQ path followed by `--check`.

GOV-07 covers all incoming city transfers. Trade, propaganda and conversion
share one call. Military capture has its own call after normal capture loss.
CAMP-04 covers tribal combat units, including both Galley paths and hostile
village Warriors. The village Settler retains its ordinary rank.

ENV-01 to ENV-08 (borders, sight, healing, Radar Towers, Airfields, Outposts) and
mobilization, drafting, martial law, movement, airlifts, paradrops, wonders and the
trade network are built. Every agreed gap from `../civ3-evidence/audit29` is built.
Civ III's map generator (MAP-02, `audit35`) is built as
the option `--map-generator civ3`; Genesis stays the default by the owner's choice. The audit records LAT-01 through LAT-57 as built.
Batches 39–42 added computer Workers, spare defenders, air defence, terrain,
founding, pillaging, ships and tile improvements. See the [later readings](civ3-rules-audit/later-readings.md)
and [coverage review](civ3-rules-audit/coverage-review.md).

The [final 13 routines](civ3-rules-audit/routine-review.md) have paired
readings. The scan finds citations for all 159 likely gameplay entries.
The [eight implementation checks](CIV3_RULES_AUDIT.md#implementation-checks)
brought the inventory to 351 rows. The [three follow-up passes](civ3-rules-audit/three-passes.md)
bring it to 354 rows, 319 built and 35 closed. The [production and Academy review](civ3-rules-audit/production-and-academy.md)
completes the LAT-19 check. The audit has 351 paired checks and three
direct BIQ checks. These counts describe
the listed decisions. They do not establish full executable parity.

- COM-64 through COM-66 cover pillage attack use, craters and lethal
  bombardment credit. GOV-11 preserves draft movement, WRK-04 resolves
  forest ties in native order and LAT-42 doubles the pre-discount score
  of a human leader strictly above twice the runner-up's power.
- DIP-13 replaces the giver-only embargo rule. Either partner's clause
  binds both. The save representation still records who made the offer.
- UNT-11 adds Shift-U for all eligible units of the selected type. The
  Military Advisor quotes one total and requires funds for the group.
- AI-04 and AI-05 correct wonder duplication and nuclear production counts.
  AI-08 and AI-09 correct naval demand and deficit scoring.
- AI-06 and AI-07 change early defence priorities and exploration before
  retreat. [Failed searches](civ3-rules-audit/routine-review.md#exploration-reset-timing)
  persist by owner and region across turns and saves. A ship can retry
  when it gains a previously untried safe depth. Format 0x4B stores the
  history. Older supported saves start with empty history.

The resource pass confirms TRD-07. Keep scenario placement and princess
travel separate from normal map generation and retreat. No installed BIQ
supplied legal telepads. The Civilopedia Age of Science bonus stays.

## Known problems

Start with the [power, cargo, renewal and exploration review](civ3-rules-audit/power-and-renewal.md).
Format 0x4C stores live AI exploration orders, culture income and mixed
peace deal IDs. Older deals have no peace marker. The [paired follow-up](civ3-rules-audit/targets-counters-and-turns.md)
covers target selection, editable quotes and alternate turn schedules.
The [route, valuation and timer review](civ3-rules-audit/routes-prices-and-timers.md)
adds reusable Explore searches, recipient pricing and individual Turnless
deadlines. Save format 0x4D preserves directions and the optional clock.
The eight-turn fixture changed with the new paths. The [next review](civ3-rules-audit/movement-refusals-and-sync.md)
covers Explore occupancy, named refusals and Turnless peer timing.
Scenario visibility overrides, AI-initiated trade policy and network
delivery remain outside the check. Turnless city production runs on city deadlines. The world
tick posts national income and science.

Read the [follow-up](civ3-rules-audit/follow-up.md) for earlier findings. It records the
six independent pairs, additional fixes and remaining evidence limits.
The earlier [implementation audit](civ3-rules-audit/final-audit.md) lists
specific regression cases, estimates and intentional differences.
VIC-02, WON-04, LAT-36 and ENV-03 have regression tests and corrections.

- In Anarchy the program lets Scientists go on working, the Civilopedia says research stops.
  We follow the Civilopedia (LAT-37). The [advisor handlers](civ3-rules-audit/coverage-review.md#research-and-anarchy)
  have no explicit veto. Upstream control availability remains unverified. Ours locks the rates.
- `naval-ai-assault`, `naval-second-wave` and `overseas-offensive` pass on seeds 42, 7, 99 and
  1 to 5. LAT-30 changed what the last two check, so do not compare them with older results: the
  second wave no longer has to hold the port, and loses it at the end on 99 and 5, where the
  rules before held it on all eight. `naval-ship-combat` gives each side an island city, since a
  nation without a city or Settler is out of the game, and passes on 42, 7, 99 and 1 to 3.
- `City::confused_citizens` used to count down below zero, which gave every city a content
  citizen more each turn. It now stops at none. Games run before that fix had far happier cities,
  so do not compare their pace with later ones: `space-victory` needed 55 turns then and up to 140 now.
- `sonata-buildup-siege` runs 45 turns and checks only that Sonata plans siege units
  and builds an attacker and a Catapult in peace; `sonata-buildup` and `sonata-siege`
  cover the declaration, launch, bombardment and capture.
- Sonata's strike builds (2026-12-20). A city within reach of any foreign unit, at
  peace or not, was barred from building for a strike force. In the buildup fixtures
  seat 0's parked unit barred three of four cities, so one city making three shields
  built the whole force. Now only a unit at war within reach, or a front, bars it
  (`Survey::at_risk`). Run for 70 turns, the walled fixture then declares war on turn
  73 and takes the town on turn 78 on seeds 42, 7 and 99.
- Sonata's attackers at war (2026-12-20). Once war began, the attackers built for a
  strike went into the garrisons of newly founded cities, because they were kept out
  of garrisons in peace only. They are now kept out while a campaign target still
  wants attackers as well (`offensive` in `sonata/plans.rs`). `sonata-buildup` passes
  on 12 of 12 seeds with both changes (11 before either, 7 with the first alone).
- Sonata's Settlers and unseen cities (2026-12-20). A unit sees one tile on flat
  land, so a Settler can stand two tiles from a city it does not know; the game
  then refuses the founding that Sonata's own check allowed. Sonata kept only the
  last refused tile and tried the next one beside it: in the small seed-99 game a
  Settler was refused three times beside one Egyptian city and took 24 turns to
  found. It now infers where the city stands from the foreign border it sees
  (`sites::suspect_cities`), keeps up to 16 such tiles in its memory (layout 13) and
  scores no site within the spacing rule of one. That Settler founds 11 turns sooner.
  Sonata still picks sites whose surroundings are half unexplored and far from home,
  and is still eliminated in that game (turn 240, was 223).
  `air-counter-defense` starts its cities on Wealth, so that the first order of an undefended
  city (AI-02, a Mobile SAM) no longer counts. Rome then orders a Jet Fighter on 42 and no air
  defense within the run on 7 and 99. Its control passes.
- `wartime-upkeep-shock` checks the science floor of LAT-25 and the frontier, and reports forced
  upkeep losses. `sonata-siege-control` passes with a veteran guard. `sonata-siege` and
  `sonata-air-strike` turn on bombardment luck: they pass on 42, 7 and 99 but not on every seed.
  `sonata-outclassed` fails on 7, where the neighbour never attacks.
- LAT-42 rewrote `border-offensive`, `distant-offensive` and `overseas-offensive` for planned wars;
  all pass on 42, 7 and 99. `border-reinforcements` is gone with the muster it tested.
  `space-industrial-loss` now destroys only a city that is alone on its part, and passes on 83, 42, 7 and 99.
- Sonata, our own agent, was warned of wars prepared against it. No rule warns it now.
- Computer nations in Republic often cannot pay for their units and lose some. The program does not
  hold back attackers, defenders or Settlers for their cost either (LAT-31).
- Airdrops (LAT-36) now double improvements in city work areas (bit 17). The empty-tile strategic bonus remains unclear. No long game has yet reached
  drops or nuclear strikes by computers; tests and the scenario `ai-paradrops` cover them.
- Helicopters (LAT-41): no computer built one in 450 turns on seeds 7 and 42, so only tests cover
  how computers fly them.
- War and peace (LAT-42, LAT-43): There is no button to threaten a computer for peace.
- COM-55 requires moves to intercept. The two readings agree on that condition
  and trace refresh to normal leader unit processing. See the
  [refresh order by mode](civ3-rules-audit/targets-counters-and-turns.md#alternate-turns).
- COM-17 uses a sixth in the executable regardless of the Academy. CivCraft
  retains the owner's fourth for the benefit promised by the Civilopedia.
  Its exact magnitude remains unknown.

## Then keep converting rules

Keep going until every gameplay rule has been
checked against the original program and matched where the evidence is definite.
The owner has approved this; do not ask again for each rule.

For each area, following the workflow in
[`CIV3_RULES_AUDIT.md`](CIV3_RULES_AUDIT.md):

1. List its rules from `AGENTS.md` and our code. Include rules that rest on forum
   posts, on Freeciv or on "no definite source". Those are the likeliest to be
   wrong: production switching was one.
2. Have two agents read each rule in the program separately, without seeing each
   other's work. [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md) explains how.
   `civ3-evidence/audit9/BRIEF.md` is a brief to copy. The disassembly and
   helpers it names are now in `civ3-evidence`, not the old scratch folder.
3. Check the BIQ and the Civilopedia for the same rule.
4. Add rows and evidence to the audit. Build what is definite, with the worked
   example as a test. `civ3-evidence/BUILD.md` and `PARALLEL.md` are the builder
   briefs; their folder names and batch notes are out of date.
5. Tell the owner what changed in play and which earlier decisions it replaced.

Areas covered in the initial pass, with remaining work tracked in the audit:

1. Governments: anarchy length, government bonuses, celebration
2. Workers and terrain: job times, forest clearing, colonies, resources appearing
   and running out
3. Diplomacy and trade: what a deal is worth, treaties
4. Barbarians and villages: camps, uprisings, what a village gives
5. Units: upgrades, experience from buildings, ships lost at sea, nuclear weapons
6. Victory and score
7. Everything under "Provisional values" and "Still open" in `AGENTS.md`
8. AI behavior (large)
9. Map generation (large)

Economy, combat, culture, Leaders and Golden Ages are audited. Rules there can
still turn out to be missing from the table; add them when found.
