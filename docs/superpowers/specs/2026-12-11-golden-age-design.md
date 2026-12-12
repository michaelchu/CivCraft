# Golden Age (Civ III Conquests)

Status: proposal only. No code until the owner signs off (AGENTS.md "Golden
Ages. Not implemented. Write a design spec first ... get the owner's sign-off
before any code"). Date: 2026-12-11.

## Goal

Add Civ III's one-per-game Golden Age: a 20-turn period of extra shields and
commerce, started by completing great wonders that together carry a
civilization's two traits, or by a flagged unique unit winning a battle. Design
it against the trait flags already kept for it.

## Current behaviour

- Not implemented. `rg -i golden` finds only unrelated text. AGENTS.md
  "Civilization traits" records that wonder trait flags are "kept for Golden Ages".
- Trait flags: `traits` on all 83 building records in
  `data/rulesets/civcraft/content/buildings.toml` and
  `tests/fixtures/civ3_building_records.json` (BIQ BLDG "other characteristics").
  29 records carry the `wonder` flag. Civ traits: two bool flags per civilization
  in `civilizations.toml` (31 civs, every one has exactly two), exposed as
  `CivTrait` (`crates/civcraft-rules/src/rules/native/civilizations.rs:124`).
  The simulation reads `Player::civilization_id`
  (`crates/civcraft-sim/src/sim/state/model/entities.rs:478`).
- `Rule.golden_age_duration = 20` is in `tests/fixtures/civ3_rule_records.json`
  (RULE record); no code reads it.
- Related, already built: Scientific Leaders (`military/great_leader.rs:214`,
  `unit.scientific`) that may only rush production; We Love the King Day
  (celebration) in `finance/economy/city_mood.rs`.
- Tile yields: city tile output lives in
  `crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`; trait yields join the
  tile before government effects so the Despotism penalty takes them back.
- Unique unit flag: no PRTO "Starts Golden Age" field is extracted into
  `units.toml` or any fixture (checked: no `golden` key).

## Evidence

Definite:

- Duration: RULE `golden_age_duration` = 20 turns
  (`tests/fixtures/civ3_rule_records.json`).
- Wonder trait flags and civ trait flags (fixtures above). They corroborate the
  community lore: Pyramids carry Agricultural/Industrious/Religious, Great Wall
  Industrious/Militaristic, Statue of Zeus Militaristic/Religious, Colossus and
  Great Lighthouse Commercial/Expansionist/Seafaring, Mausoleum
  Scientific/Seafaring, Internet all eight.
- The BIQ PRTO has a per-unit "starts golden age" ability; its description is
  "Determines if the unit can trigger a golden age if it wins a battle"
  (Editor text quoted at
  https://forums.civfanatics.com/threads/editor-rules-explained.210035/; the same
  page says several wonder traits "may trigger golden ages if all traits are met
  in combination with other wonders"). The flag values per unit still need
  extraction from `conquests.biq` (OPEN Q6).
- Civilopedia mirror (civfanatics.com/civ3/civilopedia/*): no Golden Age page and
  no Golden Age text in the Governments, Wonders or Improvements pages (checked).
- Conquests manual, 2005 (Steam PDF
  https://cdn.akamai.steamstatic.com/steam/apps/3910/manuals/manual.pdf; not
  definite): no Golden Age text anywhere (searched "golden", "celebrat"); only
  "We Love the King Day" and the Scientific Great Leader entry below.

Community (grade each; all pre-date or ignore Conquests changes unless noted):

| Claim | Sources | Grade |
| --- | --- | --- |
| A civilization can have at most one Golden Age per game | Kekkonen/Peoux/JayKay (https://apolyton.net/forum/miscellaneous/archives/civ3-general-archive/46602-golden-age-what-trigger, 2001); Konquest02 (https://apolyton.net/forum/miscellaneous/archives/civ3-strategy-archive/79768-civilizations-and-their-golden-age, 2002); CivFanatics FAQ "A civilization can only have 1 in a game" (https://forums.civfanatics.com/threads/frequently-asked-questions-civ3-play-the-world-conquests.170282/) | community, consistent, 3 sources |
| Trigger A: a unique unit wins a battle against another civilization (not barbarians) while the civ has not had its Golden Age | Peoux 2001 (not barbarians), hetairoi22/Spiffor 2002 (https://apolyton.net/forum/miscellaneous/archives/civ3-general-archive/54862-how-do-you-control-golden-age), FAQ | community, consistent; "not barbarians" single post |
| Trigger B: building a great wonder, or a combination, that covers the civ's traits; no randomness | Peoux "either a wonder with both traits ... or two wonders that together cover the two traits"; Spiffor (French need a commercial wonder in addition to an industrial one); Editor text above. JayKay called it "a little random" from one game | community, consistent except one dissent |
| Whichever trigger fires first starts it | Peoux | community, single |
| Length 20 turns (and matches RULE) | Konquest02 2002, FAQ "20-turn period" | RULE definite; the rest agrees |
| Effect: +1 shield on tiles already producing at least 1 shield and +1 commerce on tiles already producing commerce; flat, not a doubling | FAQ ("tiles producing at least 1 commerce or production get one extra"), aaglo/Arrian 2002 (shields only confirmed explicitly); a Fandom summary disagrees on commerce (https://civilization.fandom.com/wiki/Golden_Age_(Civ3), page not retrievable this pass) | community; commerce part disputed |
| Despotism tile penalty still applies to the bonus | FAQ | community, single |
| Changing government does not end it; Peoux's GA ended 3 turns after leaving 6 turns of anarchy | Peoux/Kekkonen anecdotes 2001 | anecdote only |
| Scientific Great Leader: "boost science in a city for 20 turns or Hurry City Production" | manual p.105 (printed manual); the Civilopedia `GCON_Age_of_Science` is quoted as "a 20-turn period in which the scientific research of each city ... is 25% more productive", only an "Age of Science" and only from a Scientific Leader (https://github.com/C7-Game/OpenCiv3/issues/1005, secondhand quotation; the issue itself says the bonus may not work in the shipped game) | manual vs secondhand Civilopedia disagree on "a city" vs "each city" |
| Conquests survey: Scientific leaders "can be used up in rushing wonders" and "increasing scientific research by 25% for 20 turns in every city" | https://forums.civfanatics.com/threads/conquests-features-comprehensive-survey.61791 | community |

No source I opened ties a military Great Leader, Army victory or the Heroic
Epic to a Golden Age. A 2002 post that a Golden Age ended early when the
Colossus completed (Arrian) is unexplained; ignore it.

Feasibility check against our data (`traits` of non-trait-free wonders vs the 31
civs): single wonders that alone cover both traits exist for Egyptians
(Pyramids), Chinese (Great Wall), Japanese (Zeus), English (Colossus and others),
Celts, Maya, Sumerians (Cure for Cancer), Byzantines (Mausoleum), Hittites and
Portuguese. The other 21 civs need two wonders (for example Romans: Leonardo's
or Sun Tzu's for Militaristic plus United Nations for Commercial). The Internet
carries all eight traits and would trigger every civ's Golden Age; so would any
late combination (OPEN Q2).

## Proposed rules

1. **State (per player, additive).** `Player.golden_age_start_turn: Option<i32>`
   (the turn it began; the age is active while `turn < start + RULE.golden_age_duration`)
   and `Player.golden_age_taken: bool` (the one-per-game latch). Both
   `#[serde(default)]`. The duration is read from the RULE record, not a copy of
   20 (add `golden_age_duration` to `settlements()`-adjacent rules data).
2. **Trigger B (wonders).** When a civilization completes a great wonder, and
   `!golden_age_taken`, compute the union of `traits` of all great wonders it
   currently owns (not destroyed, not obsolete: OPEN Q3). If that union contains
   both of the civilization's verified traits, start the age. AGENTS.md rule:
   traits come from the verified flags only; a civilization with fewer than two
   verified traits never qualifies (every current civ has two).
   Wonders the Internet-style "all traits" record includes every trait.
3. **Trigger A (unique unit).** When a unit whose type carries `starts_golden_age`
   wins a fight against a civilization (not barbarians) and `!golden_age_taken`,
   start the age. Hook: `settle_combat_promotions` (`combat.rs:1137`) beside the
   Great Leader roll. Needs the flag extracted from `conquests.biq` (Q6); until
   then the trigger is wired off, not guessed from unit names ("Do not infer
   missing civ traits from names").
4. **Duration.** `golden_age_duration` (20) turns from the turn it starts, counted
   in turns, running through anarchy and any government change (anecdote;
   the simplest reading). Setting `golden_age_taken` at the start.
5. **Effect.** For every city of the owner, each worked tile (and the city
   centre tile) that already yields at least 1 shield gains +1 shield; each that
   already yields at least 1 commerce gains +1 commerce. Applied with the trait
   yields, before government effects, so the Despotism penalty takes tiles of 3
   back down (FAQ). Commerce part is OPEN Q1 because of the disputed source.
6. **Scientific Leader tie-in.** Do not merge: the Civilopedia/manual present
   "Age of Science" as a distinct 20-turn research boost started by a Scientific
   Leader, not a Golden Age. Recommended: keep it out of this change; if the
   owner wants it, add a second use for the existing Scientific Leader (consume
   to start `science_boost_until`, +25% beakers per city) without touching
   `golden_age_taken` (OPEN Q4). AGENTS.md already records the Leader as rushing
   only.
7. **Military Leader tie-in.** None (no source). The Heroic Epic keeps only
   raising leader odds.
8. **Notices.** Popup on start and end for the owner; a visibility-safe event for
   others ("The X are entering a Golden Age"). The `script.txt` keys are not
   available in this environment, so name them when a builder has the
   installation (OPEN Q5).
9. **AI.** No special behaviour in the first change (AI stays at the Freeciv
   Normal profile; its wonder preference is unchanged). The AI gets the effect
   automatically. Optional later: wonder choice bonus for completing trait
   coverage, designed with `shared-strategy`.

## Data and save impact

- Two additive `Player` fields with `#[serde(default)]`; old saves load as "no
  Golden Age yet, not taken". Saves are disposable per AGENTS.md anyway.
- Rule data: expose `golden_age_duration` from the RULE fixture to the engine;
  add `starts_golden_age` to the unit catalog after extraction (new fixture
  `tests/fixtures/civ3_unit_golden_age_flags.json` plus a guard test, as other
  BIQ extractions do).
- `docs/SIMULATION_STATE.md` lists persisted fields; add them there.
- Headless report: add `golden_age_start_turn` and `golden_age_taken` per
  civilization to the observation summary.

## Tests and scenarios

- Unit: union-of-traits rule per civ (Pyramids alone for Egypt; Zeus alone for
  Japan; Romans need two); latch once; no trigger from barbarians; duration
  boundary at turn start+20; yield bonus only on tiles already yielding; Despotism
  penalty applied after the bonus; captured/destroyed wonders; save round trip.
- Fixture guard: every wonder trait list matches
  `civ3_building_records.json`.
- Release scenarios (new): `golden-age-wonder` (Egypt builds the Pyramids,
  assert start, 20-turn end, one only, with a control civ), `golden-age-unit` once
  Q6 is solved. Seeds 42/7/99.
- Regression: `culture-wide-vs-tall` (`--turns 40`), `shared-strategy`, and
  `scripts/run-scenarios.sh`, since the yields change AI economies.

## Open questions for the owner

- Q1. Does the bonus include commerce, or only shields? Community: FAQ says both;
  the 2002 threads discuss shields. Recommended: both.
- Q2. Is the Internet (all traits) allowed to trigger every civ's age? It is a
  late wonder; recommended: yes, as the flags say.
- Q3. Do obsolete, captured or destroyed wonders count toward the trait union at
  the moment a new one completes? Recommended: only wonders still owned and not
  destroyed; obsolescence ignored (Civ III keeps the trait flags).
- Q4. Implement the Scientific Leader "Age of Science" (+25% research per city
  for 20 turns) as a separate option? Manual says "a city", the Pedia quotation
  says every city; the quoted source says it may be inert in the real game.
- Q5. Notification text: keys from `script.txt`, or custom?
- Q6. Extract the PRTO golden-age unit flag from `conquests.biq` and approve
  Trigger A (unique unit win), including the "not barbarians" condition.
- Q7. Should difficulty or AI ever block it? Recommended: no.

## Risks

- Evidence is old forum lore (2001-2002) and one FAQ; no definite source for the
  effect size, trigger details or government interaction. Only the 20-turn
  duration and trait flags are definite.
- Economy: +1 shield and +1 commerce on every producing tile is about a 25-30
  percent output rise for 20 turns; it can swing AI/human balance and the
  `culture-wide-vs-tall` check. Test before enabling for AI.
- A despotic Golden Age is "a wasted GA" (Arrian); the AI should not choose
  wonders for it, which this change does not add.

## Owner decisions (2026-12-11)

- Q1: the bonus applies to shields and commerce on tiles already producing at least one.
- Q2/Q3: only owned, non-obsolete wonders count toward trait coverage; the Internet counts as all traits and may trigger every civilization's age once.
- Q4: the Scientific Leader's "Age of Science" gets a separate spec later.
- Q6: use the unique-unit golden-age flag from `conquests.biq` (PRTO), excluding barbarians and only for the first age. The flag must be extracted into a fixture first; the install is not available here, so this part waits.
- Q5 and Q7 (notification text, difficulty gating): open; use the spec's recommendations (difficulty never blocks it).
