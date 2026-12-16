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

## Current state

Both branches are merged into local `app/main`. The combined changes passed
`scripts/check-rust.sh` after fixes for Wealth, dependency boundaries and
outdated test expectations. All 2,859 active tests and both doc tests passed,
including save fingerprints and compatibility. Ten tests are ignored by default.
The owner asked to skip standalone scenarios and simulated comparisons.
Visual review and publication are pending. Keep both worktrees until publication.
Never commit `../civ3-evidence`.

## Remaining verification and publication

5. **Deferred by owner. Compare simulated games** before (`900ee8dc` for everything, `21eec44e` for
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
7. Review any test failures against the evidence before changing expectations.
8. **Push**, then remove the two worktrees and their branches.

## Known problems

- Computers do not build Barricades or Radar Towers. The program's rules for that
  were not fully read (`0x460864`, `0x456f50`).
- Computers rarely build Aqueducts, so many of their cities stay at size 6.
- The BIQ extractor now writes building traits. Verify against the installed BIQ.
- COM-55 requires moves to intercept. The two readings agree on that condition
  but do not establish when moves refresh relative to the enemy phase.
- Computers see no defensive value in a Coastal Fortress.
- Not settled, so ours was left alone: the Military Academy's Army bonus (COM-17)
  and the yield of a polluted tile (ECO-49).

Audits still to do, both large: AI behavior and map generation. How to read the
program is in [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md).
