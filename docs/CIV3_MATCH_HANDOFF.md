# Handoff: matching Civ III

Written 2026-12-15, when the session ran low on usage. Delete this file once the
work below is pushed. It lists only what the code, `AGENTS.md` and
[`CIV3_RULES_AUDIT.md`](CIV3_RULES_AUDIT.md) do not say.

## What the owner decided

- The goal is to match Civ III wherever the evidence is definite (the program,
  `conquests.biq`, the Civilopedia), even over earlier owner decisions. Say which
  ones a change replaces.
- The Civilopedia outranks the program. A rule read only from the program needs
  two independent readings that agree. If the evidence is unclear, leave our rule
  alone and report it.
- Add nothing that Civ III does not have. Custom systems (espionage, religion,
  vassals) stay.
- Merge every group first. Then build once, run every test once, and compare games
  once. Push everything together after that.
- Show visible changes with before and after screenshots before pushing them.
- Open one game window at a time. Many at once crashed the Mac twice. Use headless
  runs for everything else.
- Use subagents in parallel where it helps, at most three builders at a time.
- Keep commits to your own files. Do not stash, reset or switch branches in `app`.

## Where the work is

| Place | Branch | Holds |
| --- | --- | --- |
| `CivCraft/app` | `main`, not pushed | All finished groups, merged: rushing and research, culture, combat, happiness, Leaders, Barricades and Radar Towers |
| `CivCraft/wt-combat` | `civ3-combat`, from `1b012826` | Bombardment and aircraft, COM-37 to COM-58 and COM-60 |
| `CivCraft/wt-culture` | `civ3-culture`, from `16affb50` | Production switching, ECO-59 to ECO-61, and three broken tests |
| `CivCraft/civ3-evidence` | not in git | Every evidence report, the disassembly and the Civilopedia text. Never commit it |

`git log origin/main..main` lists the unpushed commits. The full test suite has not
run on any of them.

## What is left

1. **Merge `civ3-combat` into `main`.** It is finished. Expect conflicts in `io/save/schema.rs`: keep both
   sides and the one `0x41` header, which no pushed version uses. Combat also
   needs:
   - `radar_tower_bonus` for attacker and target in the sums of
     `bombard_strengths` (`military/bombardment.rs`), not in `object_defense`.
     Then remove the `radar_bombard_power` calls it replaces.
   - the `record_war_damage` calls kept or repeated in new bombardment code:
     `fire_damage` for each unit hit, 1 for a building, citizen or improvement
     lost, 2 for a kill by air defenses, 8 for each nation hit by a nuclear weapon.
2. **Write production switching and fix the three broken tests.** See "State of
   the two branches" below.
3. **Regenerate the golden saves once**, in `io/save/tests.rs`. Their values are
   known to be stale.
4. **Run everything once:** `scripts/check-rust.sh`, the full test suite, then all
   headless scenarios, one at a time. The groups ran only their own tests, so
   expect failures. Decide for each whether the new rule changes the expectation
   or the code is wrong.
5. **Compare simulated games** before (`900ee8dc` for everything, `21eec44e` for
   the unpushed part) and after, at Regent and Deity. Look at:
   - the turn each era starts, and advances at turns 100, 200 and 300
   - whether computers still attack well and take cities, and how long wars last
   - cities changing sides, and whether that snowballs
   - disorder, celebration, city sizes, land per nation
   - how often computers rush, and whether they still build Walls and Coastal
     Fortresses
   - turn time
6. **Take screenshots and show the owner:**
   - the Fortress picture (it wrongly used the Barricade's), Barricade, Radar Tower
   - border shapes, and roads under small cities
   - the question when a city wants to join, and the new game option for it
   - the Scientific Leader's new button, and Leader names
   - anything visible from bombardment and switching
7. **Mark the rows built** in the audit and update `AGENTS.md` where a branch has
   not done so.
8. **Push**, then remove the two worktrees and their branches.

## Known problems

- Failing on `main` because of these groups, and assigned to `wt-culture`:
  `ai_code_does_not_write_world_state_directly`,
  `sim_folders_only_depend_downward`, `a_refused_hurry_only_says_why`.
- Computers do not build Barricades or Radar Towers. The program's rules for that
  were not fully read (`0x460864`, `0x456f50`).
- Computers rarely build Aqueducts, so many of their cities stay at size 6.
- `scripts/civ3_biq_extract.py` would drop the `traits` column of the building
  fixture if run again.
- Not settled, so ours was left alone: the Military Academy's Army bonus (COM-17)
  and the yield of a polluted tile (ECO-49).

Audits still to do, both large: AI behavior and map generation. How to read the
program is in [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md).

## State of the two branches

- **`wt-combat`:** finished and committed (`7c031de8`, `14c8f75f`), tree clean.
  Details are in `civ3-evidence/handoff-bombardment.md`. After merging, mark its
  COM rows built. COM-59 is on `main` already. Two points to check:
  - COM-55: a person's fighter on Air Superiority seems to guard only from its next
    turn, because it has no moves left during the enemy's. Confirm that against
    the evidence.
  - Computers see no defensive value in a Coastal Fortress.
- **`wt-culture`:** production switching and the three broken tests are not
  started. No code changed and the tree is clean. Every place to change is listed
  in `civ3-evidence/handoff-switching.md`. The shields from selling a building
  still need checking: the evidence conflicts. Merge `wt-combat` first, because
  moving the war damage code touches its files.
