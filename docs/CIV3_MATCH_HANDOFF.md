# Handoff: matching Civ III

Updated 2026-12-16. The rules inventory and decisions are in
[`CIV3_RULES_AUDIT.md`](CIV3_RULES_AUDIT.md).

## What the owner decided

- The goal is to match Civ III wherever the evidence is definite (the program,
  `conquests.biq`, the Civilopedia), even over earlier owner decisions. Say which
  ones a change replaces.
- The Civilopedia outranks the program. A rule read only from the program needs
  two independent readings that agree. If the evidence is unclear, leave our rule
  alone and report it.
- Add nothing that Civ III does not have. Custom systems (espionage, religion,
  vassals) stay.
- Run Rust checks and tests. The owner deferred standalone comparisons,
  simulations and visual checks for this pass.
- Open one game window at a time. Many at once crashed the Mac twice. Use headless
  runs for everything else.
- Use subagents in parallel where it helps, at most three builders at a time.
- Keep commits to your own files. Do not stash, reset or switch branches in `app`.

## Current state

All nine areas have audit entries. See the final section of the audit for
open questions. Keep `../civ3-evidence` outside Git. Verify both installed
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
the option `--map-generator civ3`; Genesis stays the default by the owner's choice. LAT-01 to LAT-43, from
`../civ3-evidence/audit30` to `audit37` and direct readings, are built (`civ3-rules-audit/later-readings.md`).

## Known problems

- In Anarchy the program lets Scientists go on working, the Civilopedia says research stops.
  We follow the Civilopedia (LAT-37). Whether a person may move the rates then is not read: ours locks them.
- `naval-ai-assault`, `naval-second-wave` and `overseas-offensive` pass on seeds 42, 7, 99 and
  1 to 5. LAT-30 changed what the last two check, so do not compare them with older results: the
  second wave no longer has to hold the port, and loses it at the end on 99 and 5, where the
  rules before held it on all eight. `naval-ship-combat` fails on 3, where the Submarine does not sink its prey in a turn.
- Four scenarios fail on 42, 7 and 99, before and after
  LAT-38: `air-counter-defense-control`, `sonata-buildup-siege`, `sonata-siege-control` and
  `wartime-upkeep-shock`. Their causes are not investigated.
- LAT-42 rewrote `border-offensive`, `distant-offensive` and `overseas-offensive` for planned wars;
  all pass on 42, 7 and 99. `border-reinforcements` is gone with the muster it tested.
  `space-industrial-loss` passes on its own seed 83 but, since then, not on 42 and 7: the nation wins, though a city
  already at the lost part finishes it, which the check does not count.
- Sonata, our own agent, was warned of wars prepared against it. No rule warns it now.
- Computer nations in Republic often cannot pay for their units and lose some. The program does not
  hold back attackers, defenders or Settlers for their cost either (LAT-31).
- Airdrops (LAT-36): what a strategic resource on an empty tile adds, and tile flag 17, which
  doubles what stands there, are not settled, so neither counts. No long game has yet reached
  drops or nuclear strikes by computers; tests and the scenario `ai-paradrops` cover them.
- Helicopters (LAT-41): no computer built one in 450 turns on seeds 7 and 42, so only tests cover
  how computers fly them.
- War and peace (LAT-42, LAT-43): a person in first place may count double as a war target; its
  source is unclear, so it is not built. There is no button to threaten a computer for peace.
- COM-55 requires moves to intercept. The two readings agree on that condition
  but do not establish when moves refresh relative to the enemy phase.
- Not settled, so ours was left alone: the Military Academy's Army bonus (COM-17)
  and the yield of a polluted tile (ECO-49).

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
