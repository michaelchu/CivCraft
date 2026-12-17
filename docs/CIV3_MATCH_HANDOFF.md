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
Drops on unexplored tiles are still open. Civ III's map generator (MAP-02, `audit35`) is built as
the option `--map-generator civ3`; Genesis stays the default by the owner's choice. LAT-01 to LAT-30, from
`../civ3-evidence/audit30` to `audit35` and direct readings, are built (`civ3-rules-audit/later-readings.md`).

## Known problems

- Computers disbanding outdated attackers and warships (`0x448051` on) has one reading,
  so it is not built. Nor is Anarchy commerce settled: ours is all luxury.
- Settlers, Leaders, Armies, artillery and ships have Civ III's escorts (LAT-27, LAT-28,
  LAT-30). The program also escorts attackers (`0x455fdb`), which is not built.
- The raider state `0x1e` of attackers is not built.
- `naval-ai-assault`, `naval-second-wave` and `overseas-offensive` pass on seeds 42, 7, 99 and
  1 to 5. LAT-30 changed what the last two check, so do not compare them with older results: the
  second wave no longer has to hold the port, and loses it at the end on 99 and 5, where the
  rules before held it on all eight. `naval-ship-combat` fails on 3, where the Submarine does not sink its prey in a turn.
- Computer nations in Republic often cannot pay for their units and lose some, about one event in
  two turns a nation over four 200-turn games. Not traced: whether the program builds fewer units then.
- The city a missile ship chooses (`0x44e8e0`) is not read.
- Where a Leader goes is ours. The program sends it to the nearest city with a build more than
  ten turns away, but seems to test an order it never sets, so a Leader may finish anything.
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
