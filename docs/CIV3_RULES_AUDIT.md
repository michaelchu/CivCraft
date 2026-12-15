# Civ III rules audit

Tracks each rule CivCraft takes from Civ III: what we do, what the original
does, what the owner decided and whether it is built. Evidence is in one file
per area. Method: [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md).

**Only implement a row whose Decision is `match` or describes a change.** A
research result is not permission to change a rule. `AGENTS.md` stays the
authority until an approved change updates it.

## Columns

- **Confidence:** `high` is read directly from the BIQ or code. `medium`
  depends on an inferred field or condition. `none` is not researched.
- **Checked:** whether a second agent derived the same result without seeing
  the first. A `no` must be resolved before a rule is built, unless the value is
  stated in the BIQ.
- **Decision:** `pending`, `match`, `keep ours` or `later`. Only the owner sets it.
- **Status:** `to research`, `researched`, `undetermined`, `approved`, `built`
  (with the commit) or `closed`.

## Workflow

1. **Research** one area, read-only. Fill in the evidence file and its rows.
   "Undetermined" is a valid result.
2. **Check** independently. Give the second agent the rule and the address, not
   the answer.
3. **Decide.** The owner sets Decision. Record `keep ours` in `AGENTS.md`.
4. **Build** approved rows, one rule per commit, with a test from the worked
   example. Update `AGENTS.md` and this table in the same commit. Compare
   headless games before and after when balance can change. Agents that edit the
   same files work one at a time.

## Economy (pilot)

Evidence: [`civ3-rules-audit/economy.md`](civ3-rules-audit/economy.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ECO-01 | Optimal cities by map size | One size too low on every size but Tiny | BIQ `WSIZ`: 14, 17, 20, 28, 36 | high | BIQ | high | pending | researched (our bug) |
| ECO-02 | Corruption: distance | distance / (2 × reference), smaller reference | distance / reference | high | no | high | pending | researched |
| ECO-03 | Corruption: Courthouse, Police Station | Halve distance, rank × 0.75 | Halve distance, + ¼ base optimal cities | high | no | high | pending | researched |
| ECO-04 | Corruption: government | Distance factor only | Distance factor and extra optimal cities | high | no | high | pending | researched |
| ECO-05 | Corruption: Communism | No distance part, 2 × optimal cities | Distance ¼ of reference, 3 × optimal cities | medium | no | medium | pending | researched |
| ECO-06 | Corruption: no link to the capital | Fixed distance term of 0.5 | Distance × 1.25 | high | no | medium | pending | researched |
| ECO-07 | Corruption: Commercial trait | +25 percentage points | + ¼ base, then × difficulty percent | medium | no | low | pending | researched |
| ECO-08 | Corruption: We Love the King Day | Shield rank × 0.75 | Shields only: halve distance, + ¼ base optimal cities | medium | no | low | pending | researched |
| ECO-09 | Corruption: AI bonus | None (owner decision) | Extra optimal cities at higher difficulties | medium | no | high | pending | researched |
| ECO-10 | Corruption: cap | 90%, less 10 per building | Same | high | no | – | – | closed (matches) |
| ECO-11 | Pollution: chance per point | 2% (owner decision) | 1% | high | no | high | pending | researched |
| ECO-12 | Pollution: from citizens | 1 per citizen above 12, at most 1 with Mass Transit | Same | medium | no | – | – | closed (matches) |
| ECO-13 | Pollution: Recycling Center | At most 1 from buildings | Same | high | no | – | – | closed (matches) |
| ECO-14 | Gold rush at zero shields | Double price | | none | no | medium | pending | to research |
| ECO-15 | Research time limits | Listed as provisional | BIQ `RULE`: 4 to 50 turns. Use not read | medium | no | medium | pending | to research |
| ECO-16 | Food box | Listed as provisional | | none | no | high | pending | to research |
| ECO-17 | Unit and building upkeep | Not compared | | none | no | medium | pending | to research |
| ECO-18 | Specialist yields | BIQ and community | | none | no | medium | pending | to research |

## Next areas

Combat and retreat, culture flipping, Great Leaders, then growth and disease.
Leave AI behavior and map generation until last; they are far larger.
