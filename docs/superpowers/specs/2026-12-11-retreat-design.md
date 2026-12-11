# Retreat (Civ III Conquests): fast units flee a losing fight

Status: proposed, awaiting owner sign-off. Date: 2026-12-11.
Decision being implemented: AGENTS.md "Recorded exceptions: Civ III evidence
pass decisions (2026-12-11)", item "Retreat (pending)": implement retreat with
the odds already loaded (`retreat_bonus_percent` 34, 50, 58, 66); the odds and
eligibility are community-sourced and eligibility needs this design pass.

## Goal

A fast land unit that is losing a battle can survive it with 1 hit point
instead of dying, with a probability set by its veteran rank and its
opponent's. This is what Civ III's `retreat bonus` (Editor, experience level
records) is for. Today the number is loaded and never read.

## Current behaviour

- `data/rulesets/civcraft/content/experience_levels.toml` holds
  `retreat_bonus_percent` 34 / 50 / 58 / 66 for Conscript / Regular /
  Veteran / Elite (source line: "Civilization III: Conquests").
- `crates/civcraft-rules/src/rules/native/experience.rs:21-24` parses it;
  `crates/civcraft-sim/src/sim/state/unit_rules.rs:53-58` copies it into
  `ExperienceRule` under `#[allow(dead_code)]` (line 56). Nothing reads it.
- Combat is resolved in `fight_combat_rounds`
  (`crates/civcraft-sim/src/sim/military/combat.rs:961-1100`): one
  `rand_below` per round (line ~1018) until one side has 0 HP, called from
  `resolve_combat_inner` (line 805). There is no early exit.
- Armies are fought member by member (`damage_army_member`), so an Army never
  has a single "1 HP left" moment.
- `unit_move_rate` (`mobility/movement.rs:266`) gives the move allowance;
  the Unit's rank is `Unit::veteran_level` (`state/model/entities.rs:89`).

## Evidence

Definite:

1. Retreat bonus values 34/50/58/66 per experience level: the experience
   level records (BIQ `EXPR`), as loaded in `experience_levels.toml` and
   asserted in `crates/civcraft-rules/src/rules/native/tests.rs:125`. The
   Editor describes the field as "Determines the ratio of retreating when a
   fast unit is fighting a slow unit"
   (https://forums.civfanatics.com/threads/editor-rules-explained.210035/,
   community quoting the Editor help; grade: community for the wording).
2. Hit points per level (2/3/4/5) are already used (`base_hit_points`).

No definite source gives the formula, eligibility or the 1 HP rule.
`tests/fixtures` has no retreat data. The Civilopedia mirror pages
(civfanatics.com/civ3/civilopedia/units, /improvements, /wonders) contain no
retreat text (checked).

Printed manual (Conquests "Complete" manual, 2005, Chapter 8 "Retreat",
pp. 105-106; the Steam manual PDF
https://cdn.akamai.steamstatic.com/steam/apps/3910/manuals/manual.pdf).
Manuals are not definite sources under AGENTS.md, but this is the only
first-party wording:

> When a fast ground unit (the Horseman is a good example) attacks or is
> attacked, it fights until it has one remaining hit point, then moves away
> from the battlefield. Of course, if the unit is surrounded by inaccessible
> squares (oceans and enemies), it has nowhere to run and cannot retreat.
> When the battle involves an equally nimble opponent (such as another
> Horseman), retreat is not possible.

Community (forums, graded; none is first-party):

- Attacker AND defender: manual above ("attacks or is attacked"); a 2004
  CivFanatics summary says the bonus "applies both when attacking and when
  defending" (https://forums.civfanatics.com/threads/how-do-retreats-work.100878/,
  boogaboo) but also "Any unit can retreat ... if it has remaining movement
  points" (maverick_mw), contradicting the fast-only reading. Conflicting.
- Attacker only: vulture's 2002 combat calculator models only the attacker
  retreating ("Unit B never retreats"), explicitly from memory
  (https://apolyton.net/forum/miscellaneous/archives/civ3-strategy-archive/64407-civ-3-combat-calculations-with-retreat-odds).
- Fast only, fast vs slow only: "Only fast units fighting slow may retreat";
  "Units defending a city don't retreat"; needs an open square; fast = more
  than 1 movement point (Oystein, Wakboth, 2004,
  https://forums.civfanatics.com/threads/fast-unit-retreat.84527/).
- Odds: chance = 100 x A / (D + 50), A and D being the retreat bonuses of
  the retreating unit and its opponent (Oystein 2004, JMK citing BomberEscort;
  same thread and how-do-retreats-work). "Best guess", not confirmed.
  Consistency check: against a Regular opponent (D = 50) it gives exactly
  34/50/58/66, which matches boogaboo's headline numbers and JMK's observed
  ranges (conscript 29-38, regular 43-56, veteran 50-66, elite 55-75 percent).
  BomberEscort: a 50-point advantage always retreats; 0 vs 0 never does.
- 1 HP exceptions: no retreat when the opponent has 1 HP (Krayzeenbk,
  Segal, Wakboth, punkbass2000; "confirmed" by BomberEscort,
  https://forums.civfanatics.com/threads/comprehensive-retreat-study.64755/);
  a unit that starts the battle with 1 HP cannot retreat, and a fast unit
  fortified in a town cannot (BomberEscort, single post).
- Version drift: retreat was once guaranteed and became a percentage in a
  patch or Play the World (Ranos, fast-unit-retreat thread); the odds above
  describe PTW/Conquests-era testing only.
- Not stated anywhere I could open: where the attacker "goes", whether the
  defender's tile is then taken, whether the retreat check repeats.

## Proposed rules

All of this reads `retreat_bonus_percent`; no new data file.

1. **Who may retreat.** A land unit (class Land, not Army, not Leader) whose
   base move allowance is at least 2 (a `UnitRule::is_fast`, derived once on
   `UnitRule` from the BIQ `moves` field, AGENTS.md "derive new unit
   properties once"). Source: manual ("fast ground unit"); "fast = more than 1
   MP" is community (Wakboth). Ships, aircraft, missiles, Workers and
   Settlers never retreat.
2. **Which fights.** Only when the opponent is not fast. Fast vs fast: no
   retreat for either (manual, definite wording for the "equally nimble"
   case). Fast vs slow: only the fast unit may retreat. Both roles (attacker
   and defender) may retreat (manual wording), OPEN QUESTION Q1.
3. **When.** At the moment the fast unit loses a round that would take it to 0 HP:
   instead of dying, roll once. This realises "fights until it has one
   remaining hit point, then moves away". Conditions, all required:
   - opponent HP >= 2 at that moment (community, 4 independent posters);
   - the fast unit did not begin this battle at 1 HP (community, one poster,
     OPEN Q4);
   - a legal destination exists (see 5);
   - the fast unit is not inside a city (community: city defenders do not
     retreat; a fast attacker is never in the target city).
4. **Probability.** `P = clamp(100 * A / (D + 50), 0, 100)` percent, A the
   retreating unit's `retreat_bonus_percent`, D the opponent's (community,
   best guess; reproduces the loaded 34/50/58/66 against Regular). Integer
   draw: `rand_below(100) < P`. Opponent kinds without an experience record
   (barbarian animals do not exist here) use the default rank (Regular, 50).
   If the owner prefers the flat table, P = A and D is ignored (OPEN Q2).
5. **Effect.**
   - The retreating unit survives with exactly 1 HP; battle ends; no kill.
   - Attacker retreat: it stays on its origin tile (attacks never leave the
     tile), keeps whatever move fragments the attack left, and the defender
     stays put. Nothing else happens.
   - Defender retreat: it moves to one adjacent tile it could legally enter,
     with no foreign unit or city, preferring the tile farthest from the
     attacker, ties by direction order (deterministic). No such tile: no
     retreat. The tile it left is not entered by the attacker (OPEN Q3).
   - A retreat is not a win: no promotion roll for the opponent, no Great
     Leader roll (`great_leader` spec requires a kill), no kill statistics.
     The 1-HP survivor is not promoted either (it did not win).
   - Killstack is off, so a stack is unaffected.
6. **Armies.** Armies never retreat (OPEN Q5; manual says only "fast ground
   unit", and an Army "inherits only mobility" per manual p. 104).
7. **Presentation.** Reuse the existing battle clips; the loser plays its
   normal "hurt" ending and is then moved (defender) or stays. A retreat
   notice string is needed; Civ III has none known to me, so use plain text
   in `notices.rs` and note it in `CIV3_UI_OPEN_ITEMS.md`.

## Data and save impact

- No save change: the result (HP 1, new position) is ordinary unit state, and
  the roll happens inside one `resolve_combat` call.
- RNG: one extra draw only when a retreat check triggers. This shifts the
  random stream after the first retreat in every seeded run, so scenario
  goldens that record combat outcomes may change; re-record only after review.
  `tests/fixtures/freeciv_combat_vectors.tsv` tests pure combat maths and is
  not affected.
- Remove `#[allow(dead_code)]` on `retreat_bonus_percent`; add `UnitRule::is_fast`.

## AI

Freeciv's `unit_win_chance` ignores retreat, so AI attack odds slightly
underrate fast units. No change in this pass (AGENTS.md: AI stays at the
Freeciv Normal profile). Open: let the AI keep an attacker with 1 HP out of
further fights; today it already does.

## Tests and scenarios

Unit tests beside `combat.rs` (the file is already 1,600 lines, so a new
`military/combat/tests.rs` per the layout rules):

- retreat probability over 4,000 seeded duels per level vs Regular: within
  3 points of 34/50/58/66; Elite vs Conscript 79; Conscript vs Elite 29;
- never when opponent HP is 1, never fast vs fast, never inside a city, never
  with no free adjacent tile, never an Army, never a ship;
- retreating unit ends with HP 1 and defender relocates deterministically;
- no Great Leader or promotion roll after a retreat;
- same seed gives the same result (determinism).

Release scenarios: add `retreat-odds` (Runtime, seeds 42/7/99, one turn)
that stages paired Horseman-vs-Spearman attacks per rank and asserts the
counts; rerun `army-combat`, `leader-army`, `great-leader` (retreat must not
disturb Leader odds) and `scripts/run-scenarios.sh`.

## Open questions for the owner

- Q1. Can a fast defender retreat (manual: "attacks or is attacked"), or
  attackers only (2002 calculator)? Recommended: both.
- Q2. Use `100*A/(D+50)` or the flat `A`? Recommended: the formula.
- Q3. After a defender retreats, does the attacker move into the tile?
  Recommended: no (the fight ended without a kill).
- Q4. Adopt "starts the battle at 1 HP cannot retreat" (single community
  post)? Recommended: yes, it is cheap and conservative.
- Q5. Armies: never retreat (recommended) or retreat as a unit?
- Q6. Is "fast" exactly `moves >= 2`, including Elephants/Knights (2) and
  Cavalry; and Explorers (a fast unit with attack 0)? Recommended: attack > 0.

## Risks

- All eligibility rules are community-sourced and one is contradictory (Q1);
  an owner reading of Civ III may differ. Mitigation: each rule is one
  predicate in one function.
- RNG-stream shift (above).
- Retreating defenders on a Fortress or hill keep their terrain advantage and
  can chain survival; the 1 HP floor and the single roll limit that.

## Owner decisions (2026-12-11)

- Q1: fast defenders and fast attackers can both retreat.
- Q2: use `100 * A / (D + 50)` rather than the flat `retreat_bonus_percent` figures.
- Q3: the attacker does not move into the tile a retreating defender leaves.
- Q5: Armies never retreat.
- Q4: a unit that starts the battle at 1 HP can still retreat (the single-post exception is not adopted).
- Q6 (what counts as a fast unit, whether it needs attack above 0): open; use the spec's recommendation until the owner decides.
