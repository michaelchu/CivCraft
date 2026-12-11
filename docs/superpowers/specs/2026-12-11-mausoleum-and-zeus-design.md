# Mausoleum of Mausollos and Statue of Zeus (Civ III Conquests)

Status: proposed, awaiting owner sign-off. Date: 2026-12-11.
Decision: AGENTS.md "Recorded exceptions: Civ III evidence pass decisions
(2026-12-11)", item "Wonder effects from BIQ flags and the Pedia (pending)":
the Mausoleum (3 content in its city) and Statue of Zeus (a free unit every 5
turns) follow community descriptions, an owner choice, with a design pass first.

## Goal

Replace the two Freeciv civ2civ3 wonder rule sets with the Civ III effects, and
state obsolescence, requirements and interactions exactly.

## Current behaviour (Freeciv civ2civ3 rows)

- `crates/civcraft-rules/src/rules/engine_rules/effect_table.rs:305-308`:
  - `mausoleum_of_mausolos`: +1 content in each city with City Walls, and
    `mausoleum_of_mausolos_1`: +1 content in each city with a Courthouse,
    owner-wide (condition `Building Mausoleum, Player`);
  - `statue_of_zeus`: +1 military-unit unhappiness suppression
    (`MakeContentMil`), and `statue_of_zeus_1`: 1 free shield of unit upkeep
    per city (`UnitUpkeepFreePerCity`).
- `crates/civcraft-sim/src/sim/agents/advisors/advisor_buildings.rs:56-95` mirrors
  them in the AI's happiness valuation: Courthouse/City Walls +1 content when the
  Mausoleum is owned (lines 56-63), a Mausoleum value counting Walls and
  Courthouse in the city (68-77), and Zeus/Universal Suffrage as military-unit
  content (86-96).
- `crates/civcraft-rules/src/rules/engine_rules/action_enablers.rs:260,278`: the
  Freeciv `incite_city` enablers are blocked for a target owner with the
  Mausoleum (`not(Building, "Mausoleum of Mausolos", Player)`). Custom espionage
  (AGENTS.md) is separate; whether these enablers are reachable must be checked.
- `data/rulesets/civcraft/content/buildings.toml:457-478`: Mausoleum: GreatWonder,
  cost 200, upkeep 0, traits scientific/seafaring, culture 2, requires
  TECH_Philosophy, no `obsolete`; Zeus: cost 200, traits militaristic/religious,
  culture 4, requires TECH_Mathematics and the Ivory resource, obsolete
  TECH_Metallurgy. (Costs become BIQ x10 under the pending costs item; both are
  20 x 10 = 200 already.)
- A unit already exists for the Zeus gift: `units.toml:1404` `ancient_cavalry`,
  category `wonder_created` (so `NoBuild`, `unit_rules.rs:189-192`), cost 40,
  attack 3, defense 2, moves 2, `hit_point_bonus` 1, capabilities Fortify,
  Embark, Airlift (test `unit_rules.rs:460`). No code creates one.

## Evidence

Definite (fixtures, `tests/fixtures/civ3_building_records.json`):

- Mausoleum of Mausollos ("The Mausoleum of Mausollos"): unlock Philosophy; no
  prerequisite building, no required resource; `obsolete_by_technology` empty
  (never obsolete); upkeep 0; source_cost 20; traits scientific, seafaring;
  culture 2; `gain_in_every_city` and `gain_on_continent` empty; flags:
  `wonder, researchInstallation, seafaringInstallation, touristAttraction`.
  No content/happiness flag exists in the fixture for it; nothing refers to
  Walls or Courthouse.
- Statue of Zeus: unlock Mathematics; required resource Ivory; obsolete by
  Metallurgy; upkeep 0; source_cost 20; traits militaristic, religious;
  culture 4; `gain_*` empty; flags
  `militaryInstallation, wonder, placeOfWorship, touristAttraction`.
  No "creates a unit" flag is visible in the extracted fields (the BIQ
  wonder-created unit behaviour lives in the engine, not in these flags).
- Courthouse record: flags `resistantToBribery, reducesCorruption`; Walls record:
  `defence_bonus` 50, `bombard_defence` 8, flag `militaryInstallation`. Neither has
  a happiness field. This agrees with the owner decision "Courthouse and Police
  Station give no content".
- Civilopedia mirror: https://civfanatics.com/civ3/civilopedia/improvements and
  https://civfanatics.com/civ3/civilopedia/wonders (and /small-wonders/) were
  opened for this pass. They list City Walls ("+50% to defensive bonus against
  land attacks, not needed past size 6") and Courthouse ("Reduces corruption,
  reduces effect of propaganda against the city"), and 24 great wonders, but
  NEITHER the Mausoleum NOR the Statue of Zeus (nor the Temple of Artemis or
  Knights Templar): the mirror is the Civ III base/PTW text and lacks the
  Conquests wonders. So the mirror gives no definite text for these two; the
  "Pedia mirror" cannot be cited for them.

Manual (not definite under AGENTS.md; first-party wording), Conquests
"Complete" manual, Chapter 10 wonders table (Steam PDF
https://cdn.akamai.steamstatic.com/steam/apps/3910/manuals/manual.pdf):

- "The Mausoleum of Mausollos: Grants 2 Culture Points and 3 happy faces in the
  city in which it's built. Can become a tourist attraction."
- "The Statue of Zeus: Produces an Ancient Cavalry unit every five turns for
  free. This Wonder can become a tourist attraction."
- The manual's culture table lists Mausoleum 2 and Zeus 4, equal to the BIQ
  `culture` values above (corroboration).

Community (consistent with the manual):

- Mausoleum "makes 3 unhappy citizens in city happy"
  (https://forums.civfanatics.com/threads/conquests-features-comprehensive-survey.61791);
  "3 happy faces (only in the city it is built) and generates 2 culture points,
  available with Philosophy" (Ision, Dec 30 2003,
  https://forums.civfanatics.com/threads/the-mausoleum-of-mausollos-%C2%96-%C2%93the-catapult-wonder%C2%94.73461/post-1477748).
  Nobody in that thread mentions Walls, Courthouse or combat effects.
- Zeus "spawns ancient cavalry every 5 turns (requires ivory)" and "cannot be
  built but one is generated every 5 turns" (same survey); obsolete with
  Metallurgy (Pascal, 2003; the Civilopedia screenshot did not show it,
  https://forums.civfanatics.com/threads/zeus-or-no-zeus-that-is-the-question.64267);
  the BIQ fixture settles obsolescence definitively. Ancient Cavalry stats
  3/2/2 with +1 HP match `units.toml`.
- Not found anywhere: where the unit appears, who supports it, what happens
  without Ivory later, whether the 5-turn clock starts at completion, and
  whether the cavalry is capped. Those points have no source of any grade.

Conclusion: the 3-content Mausoleum and 5-turn Zeus are well supported
(manual + two community sources + BIQ culture corroboration) but not definite;
the Freeciv Walls/Courthouse rows have no Civ III support at all.

## Proposed rules

### Mausoleum of Mausollos

1. Effect: 3 unhappy citizens become content in the wonder's own city only
   (`MakeContent 3` conditioned on `Building Mausoleum, City`). It applies as an
   ordinary content effect, so it counts with the other content sources and
   cannot create contentment beyond the unhappy count.
2. Remove the Freeciv rows `mausoleum_of_mausolos`, `mausoleum_of_mausolos_1`.
   No interaction with City Walls or Courthouse: neither building gains or loses
   anything from the Mausoleum, and neither gives content (Courthouse and
   Walls keep their own BIQ effects: corruption/propaganda, defence, bombard
   defence). Obsolescence: none (BIQ field empty; keep `selected_obsolescence`
   with no `obsolete`).
3. Culture 2 per turn and tourist attraction stay as data (already match).
4. Incite protection: remove the `Mausoleum` clause from the two `incite_city`
   enablers if they are live (Q1).
5. AI: change `advisor_buildings.rs` so the Mausoleum is valued as 3 content in
   one city and the Courthouse/City Walls lines lose the Mausoleum case.

### Statue of Zeus

1. Requires Ivory (connected, same test as units) to start; Mathematics; keeps the
   BIQ obsolescence: Metallurgy known to the owner ends the effect (as other
   `obsolete` wonders).
2. Effect: every 5th turn after completion, the wonder's owner receives one
   Ancient Cavalry in the wonder's city, while the owner has not learned
   Metallurgy. The first unit comes 5 turns after the wonder completes
   (community says "every 5 turns"; the first-turn edge is OPEN Q3). It is an
   ordinary veteran-rank-default unit (Regular) with that city as home and
   normal government support and upkeep ("for free" read as no shield cost;
   OPEN Q4).
3. Remove `statue_of_zeus` (`MakeContentMil`) and `statue_of_zeus_1`
   (`UnitUpkeepFreePerCity`) rows: they are civ2civ3 and have no Civ III source
   (the BIQ flags show neither); update the AI valuation (`advisor_buildings.rs:86-96`
   keeps Universal Suffrage alone).
4. Where the unit goes if the wonder's city is captured: the new owner of the
   wonder (and city) receives it; the 5-turn clock is derived, not stored
   (rule 5).
5. Clock: spawn on turn `t` when `(t - completion_turn) % 5 == 0` and
   `t > completion_turn`. Store `completion_turn` once: either a `Player`-level
   map or the existing wonder record (the wonder is world-unique, so a single
   `Option<i32>` on the simulation is enough). Do not reuse
   `CultureBuildingAge.active_since_year` (`entities.rs:468-473`), which is in
   campaign years and is reset on capture (`culture.rs:266`).
6. Skip the spawn (without a catch-up) if the owner is at the unit cap or the
   city tile cannot hold the unit; emit a notice either way. OPEN Q5.
7. Losing the Ivory connection later does not end the wonder; the effect
   continues (the resource gates construction only; a BIQ-style reading, no
   source either way, OPEN Q6).

### Shared

- Notices: "A new Ancient Cavalry unit has been created in <city>" to the owner;
  visibility-safe (no broadcast of the unit).
- `Ancient Cavalry` stays `wonder_created` and unbuildable (`NoBuild`); the unit
  catalog test `unit_catalog_tests.rs:31` must keep passing.

## Data and save impact

- Rule tables: delete 4 effect rows; add one `MakeContent 3, Mausoleum in City`
  row; no new TOML schema fields. Update tests that name the old rows.
- State: one `Option<i32>` for Zeus's completion turn (`#[serde(default)]`); an
  old save with a built Zeus gets `None`, treated as "completed this load"
  (saves are disposable). No other state.
- Fixture guard: add an assertion that the two wonders' traits/obsolescence
  still equal the BIQ fixture (already covered by
  `matched_buildings_follow_the_civ3_biq_records`).

## Tests and scenarios

- Mausoleum: a size-8 city with 5 unhappy becomes 2 unhappy; other cities
  unchanged; Walls and Courthouse give nothing before or after; never obsolete
  with any technology (all techs known).
- Zeus: no unit before turn +5; one at +5, +10; none after Metallurgy; none for a
  rival; a captured wonder pays the captor; spawn when the tile is full or the
  cap is reached; Ivory required to build only.
- Advisor tests in `agents/advisors/tests` for the new valuations.
- Release scenario: `wonder-zeus-cavalry` (Runtime, 12 turns, seeds 42/7/99):
  staged Zeus city, expect 2 Ancient Cavalry, none after the owner is given
  Metallurgy; plus `scripts/run-scenarios.sh`.

## Open questions for the owner

- Q1. Are the `incite_city` enablers that mention the Mausoleum reachable, or dead
  because espionage is custom? If live, remove the clause (Civ III has no such
  effect)?
- Q2. Accept the manual and community text as the source despite it not being
  definite and the Civilopedia mirror lacking both wonders? Alternative: read
  the `Civilopedia.txt` from `$CIVCRAFT_SOURCE_DIR` once an installation is
  available and cite it (`#BLDG_*` entries); this environment has none.
- Q3. First Zeus unit at completion turn or +5?
- Q4. Is the unit supported normally (home city, free units, shield upkeep), or
  exempt from upkeep?
- Q5. Cap and tile policy for the spawn: skip, delay, or ignore the unit cap?
- Q6. Does the wonder keep working if the Ivory connection is cut or the source
  tile is pillaged?
- Q7. Is Zeus obsolete when the owner learns Metallurgy (the code's meaning for
  all obsolete wonders) or when anyone does?

## Risks

- A free 3-attack 2-move unit every 5 turns is strong in the Ancient era; it
  is the intended Civ III design but should be watched in `shared-strategy`
  and `wartime-funding` (unit upkeep).
- Removing `MakeContentMil` and the upkeep row changes AI wonder valuation; AI
  wonder choice may shift away from Zeus.
- Without the installed Civilopedia text the wording is manual/community only.

## Owner decisions (2026-12-11)

- Q2: accept the printed Conquests manual plus community text as the source; record it as an owner decision without a definite source.
- Q3/Q4: the first Statue of Zeus unit appears 5 turns after completion, and the unit is exempt from upkeep.
- Q5/Q6: skip the spawn when the unit cap or tile blocks it; Zeus works only while the Ivory connection holds.
- Q7: Zeus becomes obsolete when its owner learns Metallurgy.
- Q1: remove the Freeciv `incite_city` Mausoleum clauses if they are live (implementation check).
