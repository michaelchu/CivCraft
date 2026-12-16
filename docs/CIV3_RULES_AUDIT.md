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
- **Checked:** `yes` means a second agent derived the same result without seeing
  the first. `part` means only key steps were looked at again. `no` means one
  reading. Anything but `yes` must be checked before a rule is built, unless the
  value is stated in the BIQ.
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
| ECO-01 | Optimal cities by map size | 14, 14, 17, 20, 28 | BIQ `WSIZ`: 14, 17, 20, 28, 36 | high | yes | high | match | researched (our bug) |
| ECO-02 | Corruption: distance term | distance / (1.5 × reference) | distance / reference | high | yes | high | match | researched |
| ECO-03 | Corruption: Courthouse, Police Station | Halve distance, rank × 0.75 | Halve distance, + ¼ base optimal cities | high | yes | high | match | researched |
| ECO-04 | Corruption: government class | No optimal city bonus; Democracy distance × ½ | Optimal city bonus by class; Democracy distance × ¾ | high | yes | high | match | researched |
| ECO-05 | Corruption: Communism | No distance part, 2 × optimal cities | Distance fixed at ¼ of reference, 3 × optimal cities | high | yes | medium | match | researched |
| ECO-06 | Corruption: no trade link to the capital | No effect | Distance × 1.25 | high | yes | medium | match | researched |
| ECO-07 | Corruption: Commercial trait | +25 percentage points | + ¼ base, then × difficulty percent | high | yes | low | match | researched |
| ECO-08 | Corruption: We Love the King Day (shields) | Rank × 0.75 | Halve distance, + ¼ base optimal cities | high | yes | low | match | researched |
| ECO-09 | Corruption: AI optimal cities | Same as the human (owner decision) | Always Regent's 90%, plus a bonus from Monarch up | high | part | high | match | researched |
| ECO-10 | Corruption: cap | 90%, less 10 per building | Same | high | yes | – | – | closed (matches) |
| ECO-11 | Pollution: chance per point | 2% (owner decision) | 1% | high | yes | high | match | built |
| ECO-12 | Pollution: from citizens | 1 per citizen above 12, at most 1 with Mass Transit | Same | high | yes | – | – | closed (matches) |
| ECO-13 | Pollution: from buildings | Sum, at most 1 with a Recycling Center | Same | high | yes | – | – | closed (matches) |
| ECO-14 | Gold rush price | 4 per shield, double at zero shields | Same | high | yes | – | – | closed (matches) |
| ECO-15 | Research time limits | None | At least 4 turns, at most 50 | high | yes | high | match | researched |
| ECO-16 | Food box, human | 20, 40, 60; a Granary keeps half | Same | high | part | – | – | closed (matches) |
| ECO-17 | Unit upkeep in Anarchy | 1 gold per unit, none free | All units free (BIQ free units −1) | high | no | high | match | researched (our bug) |
| ECO-18 | Specialist base yields | 1 luxury, 3 science, 2 gold, 1 corruption, 2 shields | BIQ `CTZN`: same | high | BIQ | – | – | closed (matches) |
| ECO-19 | Corruption: distance metric | Longer diagonal span | Longer span + half the shorter: 1.5 × ours due north, south, east or west | high | part | high | match | researched |
| ECO-20 | Corruption: city with a Forbidden Palace | No special cap | Loses at most 20% | high | yes | medium | match | researched |
| ECO-21 | Pollution: which tile | Any eligible tile nearby, some sea included | A land tile a citizen of the city is working | high | yes | medium | match | built |
| ECO-22 | Population rush price | 20 shields per citizen | Same, double at zero shields, at most half the city | high | yes | high | match | researched |
| ECO-23 | What cannot be rushed | Great Wonders, Wealth | Also Small Wonders, Palace, spaceship parts | high | yes | medium | match | researched |
| ECO-24 | Rushing during disorder | Blocks units only | Blocks everything | high | yes | low | match | researched |
| ECO-25 | Rush unhappiness, 2 or more citizens | All ends after 20 turns | One face fewer every 20 turns | high | yes | medium | match | researched |
| ECO-26 | AI rush price | Full price | Discounted by difficulty and purpose | medium | yes | medium | match | researched |
| ECO-27 | Research cost by difficulty | AI × cost factor (owner decision), human × 1 | Above Regent the human pays more, the AI the normal price | high | yes | high | match | researched |
| ECO-28 | Leftover science | Carried over | Lost | high | yes | medium | match | researched |
| ECO-29 | Food box, AI | Same as the human | Scaled by the difficulty cost factor | high | part | high | match | researched |
| ECO-30 | Surplus food on growth | Carried over | Lost | high | part | medium | match | researched |
| ECO-31 | City size with a Hospital | 16 (owner confirmed) | No limit below 255 | high | no | high | match | researched |
| ECO-32 | Fresh water instead of an Aqueduct | River on any adjacent tile | River on the city tile, lake on or beside it | medium | no | medium | match | researched |
| ECO-33 | Longevity | No extra citizen | Cities can grow by 2 | high | no | low | match | researched |
| ECO-34 | Resisters | Eat food | Eat nothing | high | no | low | match | researched |
| ECO-35 | Building upkeep in Communism | 1-gold buildings are free (from Freeciv) | Charged | high | part | high | match | researched (our bug) |
| ECO-36 | Upkeep of captured units | Charged | Free | high | no | medium | match | researched |
| ECO-37 | Upkeep of buildings a wonder also grants | Charged | Free | high | no | low | match | researched |
| ECO-38 | Treasury cannot pay | At most one loss per turn | Can lose a building and a unit; none on Chieftain | high | no | low | match | researched |
| ECO-39 | What is lost when the treasury cannot pay | Random | Most expendable unit; never Aqueducts or Hospitals | medium | no | low | match | researched |
| ECO-40 | Specialists and city buildings | Output multiplied by buildings | Not multiplied | high | no | high | match | researched |
| ECO-41 | Specialists and wonders | Smith's and Shakespeare's add 1 each (from Freeciv) | No bonus | medium | part | medium | match | researched |
| ECO-42 | Specialists and content citizens | Each uses up one content citizen | Counted among workers only | high | no | high | match | researched |
| ECO-43 | Policeman order | After the cap | Before the cap | high | yes | low | match | researched |
| ECO-44 | Policeman, Civil Engineer availability | Always | Nationalism, Replaceable Parts (BIQ) | high | BIQ | medium | match | researched (our bug) |
| ECO-45 | Civil Engineer shields | Added to the normal stock | Separate store that units cannot use | high | no | low | match | researched |
| ECO-46 | Specialists during disorder | Gold and science lost | Still counted | medium | no | low | match | researched |
| ECO-47 | Pollution: citizen on the tile | Stays and works it | Taken off it | high | no | low | match | researched |
| ECO-48 | Rush unhappiness and luxuries | Luxuries cannot offset it | Offset one for one | high | no | medium | match | researched |

**Decide together**

- ECO-01 to ECO-09, ECO-19 and ECO-20 are one formula, and our differences partly
  cancel. Correcting ECO-01 alone would move corruption further below Civ III.
- On 2026-12-15 the owner approved matching Civ III on every row, including AI
  handicaps (ECO-09, ECO-26, ECO-27, ECO-29), the Hospital size limit (ECO-31) and
  losses when the treasury cannot pay (ECO-38). The approval covers only what the
  original does, with no added tuning.

## Next areas

Combat and retreat, culture flipping, then Great Leaders.
Leave AI behavior and map generation until last; they are far larger.
