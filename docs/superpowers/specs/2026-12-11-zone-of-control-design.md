# Zone of control: a 1-HP roll instead of a movement block

Status: proposed, awaiting owner sign-off. Date: 2026-12-11.
Decision: AGENTS.md "Recorded exceptions: Civ III evidence pass decisions
(2026-12-11)", item "Zones of control (pending)": the hard Freeciv ZOC block
is replaced by a 1-hit-point roll when a unit moves between hostile-controlled
tiles; the odds need a design pass; killstack stays off.

## Goal

Make ZOC behave as Civ III does: it never stops a move, it gives a controlling
unit a free shot at a passing enemy that can cost the mover one hit point. Fix
the odds, who shoots and who is shot, and remove the dead Freeciv blocking code.

## Current behaviour (this checkout already differs from the decision text)

The hard block is already gone from the rules, and a potshot already exists.
It is not recorded in AGENTS.md; this spec records it.

- `mobility/movement/zoc.rs:160-175` `zone_blocks_step_with_observation`
  returns `false` ("Civ III Zone of Control does not block movement ... free
  defensive potshot in `resolve_zoc_attacks`"); `zone_blocks_worker_route_step_with_profile`
  (line ~212) also returns `false`.
- `mobility/movement.rs:113-117` `PathZone::blocks_entry_from` returns `false`.
- Yet `mobility/normal_paths.rs:644-682` still classifies every node
  (`path_zone` -> `live_path_zone`, `zoc.rs:150`) and calls
  `blocks_entry_from` per neighbour, counting `normal_paths.zoc_checks`.
  `docs/ARCHITECTURE_EVALUATION.md` D2 measured 30.7M such checks in a run.
  All of it now computes nothing.
- Control source: `unit_projects_zoc` (`zoc.rs:114`) = movement class uses ZOC
  and `HasNoZOC` not set; `HasNoZOC` is `zone_of_control == 0` from the BIQ
  PRTO field (`state/unit_rules.rs:186`, test
  `campaign_zone_of_control_comes_from_the_conquests_prto_field`,
  `state/unit_catalog.rs:288`). In `units.toml` exactly 14 of 92 units have it:
  Cavalry, Tank, Mech Infantry, Modern Armor, Panzer, Cossack, Keshik,
  Conquistador, Sipahi, Paratrooper, Modern Paratrooper, Radar Artillery,
  AEGIS Cruiser, Army.
- The potshot: `military/combat.rs:653-698` `resolve_zoc_attacks`, called from
  `mobility/movement.rs:896` for every step into an empty tile. A shooter is
  the first (in neighbour order of the mover's origin tile) hostile
  (`at_war`), military, non-transported unit adjacent to both the origin and
  the destination, that projects ZOC or stands in a Fort/Fortress. Hit chance
  `attack/(attack+defense)` using `attack_power_against` and
  `defense_power_against(mover, from)`, i.e. including terrain, fortification
  and veteran modifiers on the mover's origin tile. A hit costs 1 HP, floored
  at 1 (`(hp-1).max(1)`). Aircraft, missiles and transported units are exempt.
  Tests: `combat.rs:1559-1612`.
- `enemy_zoc_controls_tile` also feeds AI guards (`agents/guards.rs:439`) and
  the explorer risk (`agents/exploration.rs:198`).
- Killstack: `combat_rules::selected().killstack` (`combat.rs:~631`); city
  tiles are protected. Unchanged.

## Evidence

Definite:

- PRTO `zoneOfControl` per unit: the 14 units above (`units.toml`, checked by
  the test named above). The Editor describes the unit ability as
  "Determines if the unit will automatically bombard passing units"
  (https://forums.civfanatics.com/threads/editor-rules-explained.210035/,
  community quoting Editor text).
- Terrain: no ZOC data in `civ3_terrain_records.json` (Freeciv `NoZoc`
  terrain flag only; Civ III has none known).

Manual (not definite, first-party): Conquests Complete manual, Chapter 7
"Terrain and Movement" (Steam PDF, linked in the retreat spec): "only certain
military units have zones of control, and that they work differently (free
attack instead of movement limitation)" and "some units can attack your units
as they pass". The Fortress/Barricade entry: "Extensions to existing
fortifications that create a Zone of Control. Barricades double the defensive
bonuses of Fortresses and also stop any unit from being able to move past the
barricades until the next turn" (this is a separate hard stop, not general ZOC).

Community, CivFanatics thread "[C3C] Zones of Control"
(https://forums.civfanatics.com/threads/zones-of-control.682034/, 2023-2024,
measured/quoted by Flintlock, Alekseyev_, Theov, Vuldacon, Ozymandias quoting
the German civ-wiki):

- Triggers only when a move "starts in the control zone and leads to another
  field of the control zone" (Ozymandias).
- No effect on units with one hit point (Ozymandias).
- "The outcome is binary and costs one HP" (Theov); "no combat occurs"
  (Alekseyev_); only 1 HP is ever lost (Vuldacon, not tested at extreme
  strength gaps).
- Chance (Flintlock, Feb 2023): `1 - 16D/(16D + A)`, i.e. `A / (A + 16 D)`,
  D the moving unit's defence, A the ZOC unit's attack or bombard strength,
  whichever is higher; Alekseyev_ agrees defence is multiplied by 16. The
  moving unit gets no terrain bonus (Ozymandias).
- "The game will always select the strongest available unit"; "the ZoC
  strength of a stack is the highest strength among all units in the stack"
  (Flintlock, 2023 and 2024).
- Cities of size 1-6 with Walls give every unit inside a control zone; at size
  7 the Walls lose this (Ozymandias, quoting civ-wiki.de; secondhand).
- Fortresses give all units inside them a ZOC (Editor Rules Explained, community).
- Whether the unit "can use them as often as desired in one round"
  (civ-wiki.de via Ozymandias) is unclear; radar artillery's status was asked
  and unanswered.

Grade: the existence and 1 HP cost are consistent across the manual, the
Editor text and four posters (good community evidence). The 16x odds are one
poster's formula with one confirmation: weak. Sources I could not open: the
Apolyton stack/ZoC threads returned no usable text in this pass; the
CivFanatics Civ3 ZoC "vanilla" article
(https://forums.civfanatics.com/resources/understanding-the-zone-of-control-vanilla.25582/)
is about Civilization V and is not evidence for Civ III.

Observation (not evidence): the Civ III bombard-defence rule already recorded in
AGENTS.md ("a shot hits with probability B / (B + D)", D built from 16-based
values) has the same shape, which makes the poster's formula plausible.

## Proposed rules

1. **Hard block stays removed.** Delete `PathZone`, `live_path_zone`,
   `blocks_entry_from`, `zone_blocks_*` and the per-node ZOC classification
   in `normal_paths.rs` (they are dead; removal also recovers the D2 cost).
   Keep `enemy_zoc_controls_tile` only if guards/explorer still need it (see AI).
2. **Who exerts.** Unchanged: units with the PRTO `zoneOfControl` flag (14),
   military, at war with the mover, not transported, hp > 0; plus any
   military unit inside a Fort/Fortress tile (community, Editor text); plus
   units in a city of size <= 6 with Walls (community, secondhand, OPEN Q3).
3. **Who is subject.** Land and sea movers of classes that use ZOC today
   (`MovementRules` class flag); aircraft, missiles, transported cargo are
   exempt (unchanged). Units with `IgZOC` are exempt (Freeciv flag, kept).
   A mover with 1 HP is exempt and consumes no random draw (community).
4. **When.** The step starts on a tile adjacent to a shooter and ends on a tile
   adjacent to a (possibly different) shooter. Current code requires the same
   shooter adjacent to both; propose "any shooter adjacent to origin and any
   shooter adjacent to destination" to match "starts in the control zone and
   leads to another field of the control zone" (OPEN Q2).
   Freeciv exemptions kept (no Civ III source, so Freeciv governs): no roll
   when the destination is the mover's own city, when the origin is a city of
   the mover, or when the destination holds an allied unit.
5. **Who shoots.** The strongest eligible shooter in range of the origin zone
   (highest of attack and bombard strength; ties by unit id). Today it is the
   first by neighbour order.
6. **Odds.** `P_hit = A / (A + 16 D)` on base stats (A the shooter's
   `max(attack, bombard)`, D the mover's defence, no terrain or fortification
   modifier, veteran rank not applied because Civ III ranks add hit points,
   per AGENTS.md). Example: Cavalry (6) shooting a Spearman (2): 15.8 percent;
   Tank (16) vs Rifleman (5): 16.7; Cavalry vs Warrior (1): 27.3. This is much
   lower than today's, which for the same Cavalry vs Spearman is roughly
   75 percent on flat ground. OPEN Q1 asks whether to adopt it or keep the
   current `A/(A+D)` (Freeciv-style strength ratio).
7. **Damage.** One roll per step; a hit removes 1 HP, never below 1 (the
   unit cannot die of ZOC). Armies: damage goes to the active member and the
   pool via `sync_army_damage` as today.
8. **Stacks.** No stack kill (killstack off). Shooters never move or take the
   tile; the mover always completes its step.
9. **Interaction with `try_defensive_bombard`** (`combat.rs:714`, a Fortress
   unit with bombard fires at passers): independent mechanisms, both may fire
   on one step (OPEN Q4); total ZOC damage per step stays at most 1 from this
   rule.
10. **Healing.** Stays as implemented and provisional (decision text).

## Pathfinding and AI

- `ai_goto_path` already routes through hostile zones (test
  `normal_paths/tests.rs:244`). Keep it; do not add a hard cost.
- Optional second step (OPEN Q5): a soft path penalty equal to expected HP
  loss, only for the AI's explorer and escort planners, kept deterministic.
  Not in the first change: AGENTS.md keeps AI at the Freeciv Normal profile.
- `guards.rs:439-443` and `exploration.rs:198` use the Freeciv notion of
  "tile under enemy control" as a danger heuristic; leave them, but they must
  read `unit_projects_zoc` only (no `PathZone`).
- Hot path: `pf_actions.rs` needs no change (it only exposes `ignores_zoc`).

## Data and save impact

None: no new state; the odds are code constants in a small `ZocRules` struct on
`settlements()`-style data or next to `resolve_zoc_attacks`. RNG streams change
because the potshot probability and the 1-HP skip alter draws; re-record seeded
goldens only after review.

## Tests and scenarios

- Update the two tests at `combat.rs:1559-1612`; add: no draw for a 1 HP mover;
  strongest shooter chosen; same-turn two steps roll twice; own-city
  destination rolls nothing; Fortress unit shoots; hit never kills; odds table
  over 4,000 seeds within 2 points of `A/(A+16D)`.
- Keep `normal_paths/tests.rs:244`; add one proving the ZOC cost is not part
  of path costs.
- Release scenarios: `zoc-potshot` (new, 1 turn, seeds 42/7/99: a column
  marches past Cavalry pickets; assert damage never exceeds one HP per step and
  nobody dies); rerun `army-combat`, `air-warfare` (aircraft exempt),
  `great-leader`.

## Open questions for the owner

- Q1. Odds: community `A/(A+16D)` (about 16 percent for Cavalry vs Spearman)
  or keep the existing `A/(A+D)` (about 75 percent)? The first is one poster's
  formula; the second is not Civ III evidence at all.
- Q2. Same shooter adjacent to both tiles (today) or any shooters (community
  wording)?
- Q3. Do units in size 1-6 Walled cities exert ZOC (secondhand), and do
  city defenders count even without the PRTO flag?
- Q4. May a Fortress bombard shot and a ZOC roll both hit the same step?
- Q5. Soft AI path penalty now or later?
- Q6. Keep Freeciv's own-city and allied-stack exemptions (no Civ III source)?

## Risks

- The odds gap (Q1) is large: it changes how dangerous passing a cavalry
  picket is, and with killstack off this is the main way to punish careless
  stacks. Balance may need a playtest.
- Deleting `PathZone` touches `normal_paths`, `routes.rs` and the worker route
  cache; run the full pathing tests and a profiled 20-turn window.
- AGENTS.md must record the potshot (it is currently an unrecorded custom
  mechanic) once the owner signs off.

## Owner decisions (2026-12-11)

- Q1: hit odds are the community formula `A / (A + 16 * D)`, replacing the current `A / (A + D)`. Evidence is weak (one poster and one corroboration); record it as an owner-chosen value, not tuned without asking.
- Q2: any adjacent shooter exerts ZOC; it is no longer required that the same unit is adjacent to both the tile left and the tile entered.
- Q3: Freeciv's own-city and allied-stack exemptions stay. Units in size 1-6 Walled cities exert ZOC (secondhand source).
- Q4: a ZOC roll and a Fortress bombard shot cannot both hit on the same step; the stronger applies.
- Q5: no AI path penalty now; add it later.
- The dead ZOC computation in `normal_paths.rs` is deleted and the potshot is recorded in AGENTS.md.
