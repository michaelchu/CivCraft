# Conversion evidence from batches 1–29

Reconciled 2026-12-17 against the [rules audit](../CIV3_RULES_AUDIT.md) and its topic files.
This index covers 61 local `report.md` files and the separate switching, river,
government, diplomacy and early production notes. The reports compare against
older builds. Their lists of differences do **not** describe today's implementation.
This archive records the original checks. For updated statuses see the
[city and combat checks](coverage-review.md#city-and-combat-checks) and
[research credit](coverage-review.md#research-and-anarchy).

Use the Conquests build identified by [the research guide](../CIV3_EXE_RESEARCH.md).
Paths below start in the local `civ3-evidence/` beside `app/`. Batch 1 is
`audit/`, then `audit2/` through `audit29/`. A reader name means
`<batch>/<reader>/report.md`. From 12 onward read both `a` and `b`, including
their named supplements. A brief or duplicate section is never another reader.

## Where the evidence went

| Batch | Readers or supplements | Destination and what to retain |
| --- | --- | --- |
| 1 | corruption, food, pollution, rush-research, specialists, upkeep | [Economy](economy.md), ECO-01–46. Separate the pollution roll from the yield of an already polluted tile. See 4 for the latter and 29 for support. |
| 2 | food, rush-research, specialists, upkeep | [Economy](economy.md). Only these four have second reports here. City science estimates and turn credit take different arguments. See below. |
| 3 | odds-a/b, retreat-a/b, bombard-a/b | [Combat](combat.md), COM-01–58. Distinguish unit combat, a bombardment target and a shot against that target. See 4 for the Cruise Missile check and 16 for nuclear effects. |
| 4 | thin-rows §§1–7 | [Combat](combat.md), [economy](economy.md). Cruise Missile, interception, recon, Academy, Barricade, pollution and hurry anger. A retained Fortress bit explains the observed priority in the code. Save loading was not traced. |
| 5 | culture-a/b | [Culture](culture.md), [economy](economy.md). Flips, resistance, assimilation, capture, culture and borders. Capture anger has only partial support. |
| 6 | thin-culture | [Culture](culture.md), [governments](governments.md). Capture gold, nationality and culture. Mobilization rounds half culture up at `0x502510`, so 5 gives 3. Scenario founding calendars remain uncertain. |
| 7 | last-rows §§1–6 | [Combat](combat.md), [culture](culture.md), [economy](economy.md). Weariness, border pass, captured treasury, barbarian entry consequences, city roads and mood order. Entry consequences alone cannot predict when a raider enters. |
| 8 | weariness §§1–10 | [Combat](combat.md), COM-61–63. Distinguish the damage record cleared each turn from accumulated points. See timing below. |
| 9 | leaders-a/b | [Leaders](leaders.md), LEA-01–22. Scientific and Military Leaders, Armies and both ages. Distinguish winning with an Army member from winning with the Army treated as a unit type. |
| 10 | report.md, switch-a.md | [Leaders](leaders.md), [economy](economy.md). Recursive cargo, computer Leader rushing, repeated rushes and first switching analysis. |
| 11 | switch-b.md | [Economy](economy.md), ECO-59–61. Wealth clears stored shields on processing without itself clearing the special-shield restriction. See below. |
| 12 | anarchy.md, bonuses.md, government.md | [Governments](governments.md). Revolution length, celebration, Agricultural yields, resettlement and overthrow. See 24 for callers and [LAT-37](later-readings.md#commerce-in-anarchy-lat-37) for commerce. |
| 13 | reports and both river-extra.md | [Workers](workers.md), [movement](movement.md). Work, resources, colonies and crossings. Engineering gates the crossing discount, not road construction. See 21 for replacement and 29 for movement order. |
| 14 | a/attitude.md, a/trade.md and reports | [Diplomacy](diplomacy.md). Treaty eligibility, duration, attitude and reputation. Later price work in 23, 25 and 26. See also [DIP-06 limits](later-readings.md#attitude-and-reputation-dip-06). |
| 15 | reports | [Camps](camps.md), [villages](villages.md). Separate the initial village roll from eligibility and rerolls. See 21 and 27 for chosen types and experience. |
| 16 | reports | [Units](units.md). Upgrades, training, sinking and nuclear strikes. A replacement clamps rank to 0–2, preserves nationality and spends the moves (`0x5cf3b1–0x5cf441`). |
| 17 | reports | [Victory](victory.md). Win tests and running score. Do not use rounded display values to break ties. See 22 for the ending bonus and titles. |
| 18 | reports | [Victory](victory.md), [economy](economy.md). Base content and specialist output. Scenario plague arithmetic below is distinct from terrain disease. |
| 19 | reports and a/early.md | [AI and map](ai-map.md). Government choice and early production. See 24 for the founding shortcut and [LAT-19](later-readings.md#what-a-computer-city-builds-lat-19) for general production. |
| 20 | reports | [AI and map](ai-map.md). World sizes, terrain, climate and starts. The early terrain classification is intermediate. Use batch 35 in [later readings](later-readings.md) for the generator and 25 for placement passes. |
| 21 | reports | [Villages](villages.md), [workers](workers.md). Research fallback, mercenary scan and replacements. Depletion can remove a colony before replacement is attempted (`0x5e5187–0x5e5257`). |
| 22 | reports | [Victory](victory.md). Bonus eligibility, displayed titles and disabled stock plague flag. Team filtering of the participant mask remains uncertain. |
| 23 | reports | [Diplomacy](diplomacy.md), DIP-08–10. City, Worker and map prices before deal adjustments. Offering both map types counts only the world map (`0x442e99`, `0x443330`). |
| 24 | reports | [Governments](governments.md), GOV-09 and [AI and map](ai-map.md), AI-02. The five direct revolution calls found do not establish a local disorder threshold. Founding and transfer pass different arguments. |
| 25 | reports | [Diplomacy](diplomacy.md), DIP-11/12 and [AI and map](ai-map.md), MAP-03. Resource values and bundle gates. Eight placement passes retain accepted starts between passes (`0x5fe9c0`). |
| 26 | reports | [Diplomacy](diplomacy.md), DIP-07 and [villages](villages.md), VIL-04. Shared evaluator with different selection steps. Computer research choice uses another mode. |
| 27 | reports | [Camps](camps.md), CAMP-04. The initializer sets rank 1 (`0x5ca5ab`). Combat spawn callers overwrite it with 0, including both Galley paths. Keep the village Settler separate. |
| 28 | reports | [Environment](environment.md), ENV-01–07. Warming, volcanoes, meltdowns, disease, interest, contact and sight. Only A proposes a base-terrain rollback at `0x5e4e20`. Civilopedia 1595–97 governs. |
| 29 | reports §§1–8 | [Environment](environment.md), [wonders](wonders.md), [governments](governments.md), [economy](economy.md), [trade](trade.md), [movement](movement.md). Structures, wonder gates, mobilization, draft, martial law, support, networks, air transport and step costs. See unresolved branches below. |

## Details that affect interpretation

### City transfers and movement

- **ECO-50, partial.** Batch 7 §5 conditions founding on a nonzero road bonus
  (`0x4b5624–0x4b56c6`). All ordinary founding terrains qualify. Capture repeats
  the setup with the new owner's advances (`0x570fa3–0x571046`). Learning Steam
  Power upgrades existing cities without an Iron or Coal check (`0x56a680`).
  The road and rail tests at `0x5e9540` and `0x5e9630` check technology too.
  A captor lacking Steam Power gets road speed on a formerly railed centre.
  This exception does not waive Worker construction requirements.
- **ECO-57, partial.** Batch 5 culture-a line 47 places the anger change beside
  clearing disorder and celebration at `0x57138e`. The reported halving excludes
  human-to-human transfers. The mood calculation in 6 and 7 does not establish
  that transfer condition or how an odd timer rounds.
- **CUL.** Batch 5 culture-a records an increment at `0xa75884` after declining
  a flip. Its later use is unknown. Batch 6 identifies a computer raze decision
  at `0x5708f5` without deriving its criteria. Neither observation establishes
  a new penalty.
- **Crossing example.** Batch 13 river supplements and 29 §8 distinguish
  a directional river edge from a tile adjoining a river. An ordinary unit
  crossing that edge on connected roads into Hills pays 6 thirds before
  Engineering and 1 after, subject to the usual movement allowance. A road
  along the bank costs 1 third in both cases (`0x58cdf0–0x58cf8d`).

### Combat, spending and production

- **COM-61–63.** Batch 8 §§4–6 places computer moves in descending seat order
  at `0x4ff2ce`, clearing the mover's record at `0x448c6c`, before ascending
  production at `0x4ff3db`. The reader infers that damage seat 5 inflicts on
  seat 3 before seat 3 moves disappears, while the reverse counts. This
  computer-versus-computer inference needs corroboration. At `0x4c4d30`
  each living enemy at war with negative points contributes
  `floor(size/4)` happy faces, capped in total at city size. Size 9 with two
  such enemies gives 4. Carryover after respawn is unproved.
- **LEA-16.** Batch 10 §1 gives the recursive slot count at `0x5cd600`.
  Each direct passenger costs one plus its own contents. An Army with three
  members needs four free slots (`0x5d4a6b–0x5d4ac5`). The carrier cannot
  itself be loaded. An ordinary transport with capacity cannot ride as
  cargo under the Army exception.
- **LEA-19, partial.** Batch 9 A §13 and B R18 agree on the type flag,
  nonbarbarian victim and first-age test at `0x5cdbb2–0x5cdc28`. A infers
  which winner reaches it from a container check. B allows a member as the
  winner. Trace the actual argument from the Army combat caller before
  upgrading the check.
- **Age of Science.** Batch 2 specialists reports that the turn-credit caller
  at `0x56c2f1` disables the optional city multiplier. The separate
  aggregate rate calculation uses `0x56e3fa`.
  Batch 9 A §6 and B R12 identify a separate total and city calculations
  (see `0x576365`, constant `0x686174`). A displayed 37 becoming 46
  does not prove where credit is applied. Trace the accumulated research
  write before inferring a missing or doubled bonus. Civilopedia 1084–90
  and 1495–99 govern the 25% bonus, 20 turns and capital requirement.
- **ECO-59–61.** Batch 11 separates clearing the status mark on completion
  (`0x4c0354`, `0x4c0cb4`) from switching (`0x4b6a70`) and the Wealth
  reset (`0x4c0fb0–0x4c0fd7`). A marked city switched to Wealth can have
  zero shields next turn and still carry the mark. The refusal also tests
  stored shields above one. The Civil Engineer store at city offset
  `+0x3b8` is separate from ordinary stock. The confirmation at `0x4b6590`
  includes that store for type 1 but the cut touches only `+0x44`. With
  20 ordinary shields, 4 Engineer shields and a new cost of 15, the
  proposed warning is 9 while the ordinary stock falls by 5. Batch 10
  rates this edge case medium confidence.
- **AI-02.** Batch 24 traces a true argument during creation and false at
  transfer (`0x4b5a77`, `0x571528`). The shortcut at `0x438c98–0x438d38`
  also requires the low two production-policy bits clear. It applies with
  no land defenders, or with exactly one if the nation has at most two
  cities, the city has size 1, no stored food and more than one net shield,
  and no living rival is at war or targeted for war. The previous-unit
  preference can bypass the shortcut at `0x438c49`. Its two scans retain
  the strictly cheaper candidate. A 10-shield attacker beats a 20-shield
  defender, but a 10-shield defender wins that tie. Do not extend this
  shortcut to general production.

### Scenario plague, disabled in stock Conquests

Both batch 18 readers describe the following arithmetic. Batch 22 verifies
that the stock GAME byte at payload offset `+0x1c5d` disables it. The checks
below are research notes for scenario analysis, with no change to base play.

1. At `0x4bac00–0x4bac9c`, let `n = min(size,12)`. The risk score is
   `n × (10 if connected to capital else 5) + 5 × commerce`. Add `4n`
   for what appears to be a walled town. The wall and commerce field
   interpretations are less certain than the arithmetic.
2. At `0x4bac9c–0x4bad29`, an uninfected city needs a draw from 0–1023
   below `floor(strength × score / 100) + floor(score / 2)`. The protective
   advance divides the threshold by eight, truncating. A connected walled
   town of six with six commerce at strength 50 scores 114 and rolls
   against 114, or 14 with protection. The literal operand at `0x4bacbc`
   is 8 (Writing in the stock BIQ). Civilopedia 428–435 and 6525 specify
   Sanitation. Scenario remapping is unresolved.
3. At `0x4ba75b–0x4ba791` infection increments the counter and costs one
   citizen above size one. Eligible non-King land units roll below
   `strength + 5 × min(counter,20)` out of 2048. A kill increases the
   counter before the additional population roll out of **1768** above
   size one (`0x4bad3c–0x4baf3f`). Reader B's example starts at strength
   50 and counter 1, giving 55/2048 then 60/1768 after a kill.
4. Reader B alone derives the scheduling jitter at `0x4fe63d–0x4fe6de`.
   With `S = floor(variance × interval / 100)` the proposed shift is
   `floor(draw(100) × S / 100) − floor(S / 2)`. Date units, edge cases
   and the loaded scenario parameters require confirmation.

### Pricing and unresolved branches

- **DIP-07 and VIL-04.** Batch 26 B works a mandatory unflavoured advance
  with no unlocks and cost 100. With one known supplier the intermediate
  values are `(41 + 100) × 2 = 282`, then 188, then 244. At the same cost
  with two known suppliers the value is 122. The village adds a 0–99
  draw outside `0x44ab10`. Batch 21 places the current research fallback
  before the depth filter at `0x56818d–0x568332`. Whether additional
  runtime unit records enter the valuation remains open.
- **ENV-08 and trade.** Batch 29 A §1 leaves the foreign structure prompt
  untraced. B §1 leaves aircraft fate on Airfield capture and colony
  bookkeeping after construction open. B §6 gives lower confidence to
  blockade coverage than to the link table. Do not infer every embargo
  outcome from a path test.
- **Support and wonders.** Both batch 29 §5 reports leave the first
  disband choice unidentified at the virtual call `0x56a113`. Separate
  that insolvency path from voluntary computer disbanding in LAT-31.
  Batches 3, 4 and 29 found no conclusive user of the Academy combat
  flag. Absence of a direct reference cannot exclude computed accesses.
  Apollo and UN questions from 29 are revisited in LAT-14–16 and LAT-20.
