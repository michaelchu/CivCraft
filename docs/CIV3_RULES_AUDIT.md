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
| ECO-09 | Corruption: AI optimal cities | Same as the human (owner decision) | Always Regent's 90%, plus a bonus from Monarch up | high | yes | high | match | researched |
| ECO-10 | Corruption: cap | 90%, less 10 per building | Same | high | yes | – | – | closed (matches) |
| ECO-11 | Pollution: chance per point | 2% (owner decision) | 1% | high | yes | high | match | built |
| ECO-12 | Pollution: from citizens | 1 per citizen above 12, at most 1 with Mass Transit | Same | high | yes | – | – | closed (matches) |
| ECO-13 | Pollution: from buildings | Sum, at most 1 with a Recycling Center | Same | high | yes | – | – | closed (matches) |
| ECO-14 | Gold rush price | 4 per shield, double at zero shields | Same | high | yes | – | – | closed (matches) |
| ECO-15 | Research time limits | None | At least 4 turns, at most 50 | high | yes | high | match | researched |
| ECO-16 | Food box, human | 20, 40, 60; a Granary keeps half | Same | high | yes | – | – | closed (matches) |
| ECO-17 | Unit upkeep in Anarchy | 1 gold per unit, none free | All units free (BIQ free units −1) | high | yes | high | match | built |
| ECO-18 | Specialist base yields | 1 luxury, 3 science, 2 gold, 1 corruption, 2 shields | BIQ `CTZN`: same | high | BIQ | – | – | closed (matches) |
| ECO-19 | Corruption: distance metric | Longer diagonal span | Longer span + half the shorter: 1.5 × ours due north, south, east or west | high | yes | high | match | researched |
| ECO-20 | Corruption: city with a Forbidden Palace | No special cap | Loses at most 20% | high | yes | medium | match | researched |
| ECO-21 | Pollution: which tile | Any eligible tile nearby, some sea included | A land tile a citizen of the city is working | high | yes | medium | match | built |
| ECO-22 | Population rush price | 20 shields per citizen | Same, double at zero shields, at most half the city | high | yes | high | match | researched |
| ECO-23 | What cannot be rushed | Great Wonders, Wealth | Also Small Wonders, Palace, spaceship parts | high | yes | medium | match | researched |
| ECO-24 | Rushing during disorder | Blocks units only | Blocks everything | high | yes | low | match | researched |
| ECO-25 | Rush unhappiness, 2 or more citizens | All ends after 20 turns | One face fewer every 20 turns | high | yes | medium | match | researched |
| ECO-26 | AI rush price | Full price | Discounted by difficulty and purpose | medium | yes | medium | match | researched |
| ECO-27 | Research cost by difficulty | AI × cost factor (owner decision), human × 1 | Above Regent the human pays more, the AI the normal price | high | yes | high | match | researched |
| ECO-28 | Leftover science | Carried over | Lost | high | yes | medium | match | researched |
| ECO-29 | Food box, AI | Same as the human | Scaled by the difficulty cost factor | high | yes | high | match | researched |
| ECO-30 | Surplus food on growth | Carried over | Lost | high | yes | medium | match | researched |
| ECO-31 | City size with a Hospital | 16 (owner confirmed) | No limit below 255 | high | yes | high | match | researched |
| ECO-32 | Fresh water instead of an Aqueduct | River on any adjacent tile | River on the city tile, lake on or beside it | medium | yes | medium | match | researched |
| ECO-33 | Longevity | No extra citizen | Cities can grow by 2 | high | yes | low | match | researched |
| ECO-34 | Resisters | Eat food | Eat nothing | high | yes | low | match | researched |
| ECO-35 | Building upkeep in Communism | 1-gold buildings are free (from Freeciv) | Charged | high | yes | high | match | built |
| ECO-36 | Upkeep of captured units | Charged | Free | high | yes | medium | match | built |
| ECO-37 | Upkeep of buildings a wonder also grants | Charged | Free | high | yes | low | match | built |
| ECO-38 | Treasury cannot pay | At most one loss per turn | Can lose a building and a unit; none on Chieftain | high | yes | low | match | built |
| ECO-39 | What is lost when the treasury cannot pay | Random | Most expendable unit; never Aqueducts or Hospitals | medium | yes | low | match | built |
| ECO-40 | Specialists and city buildings | Output multiplied by buildings | Not multiplied | high | yes | high | match | researched |
| ECO-41 | Specialists and wonders | Smith's and Shakespeare's add 1 each (from Freeciv) | No bonus | medium | yes | medium | match | researched |
| ECO-42 | Specialists and content citizens | Each uses up one content citizen | Counted among workers only | high | yes | high | match | researched |
| ECO-43 | Policeman order | After the cap | Before the cap | high | yes | low | match | researched |
| ECO-44 | Policeman, Civil Engineer availability | Always | Nationalism, Replaceable Parts (BIQ) | high | BIQ | medium | match | researched (our bug) |
| ECO-45 | Civil Engineer shields | Added to the normal stock | Separate store that units cannot use | high | yes | low | match | researched |
| ECO-46 | Specialists during disorder | Gold and science lost | Civilopedia: no revenue. The program still counts it | high | yes | low | keep ours | closed (Civilopedia) |
| ECO-47 | Pollution: citizen on the tile | Stays and works it | Taken off it | high | no | low | match | researched |
| ECO-48 | Rush unhappiness and luxuries | Luxuries cannot offset it | Offset one for one | high | no | medium | match | researched |

**Decide together**

- ECO-01 to ECO-09, ECO-19 and ECO-20 are one formula, and our differences partly
  cancel. Correcting ECO-01 alone would move corruption further below Civ III.
- On 2026-12-15 the owner approved matching Civ III on every row, including AI
  handicaps (ECO-09, ECO-26, ECO-27, ECO-29), the Hospital size limit (ECO-31) and
  losses when the treasury cannot pay (ECO-38). The approval covers only what the
  original does, with no added tuning.

## Combat

Evidence: [`civ3-rules-audit/combat.md`](civ3-rules-audit/combat.md)

Rows marked `owner decision` contradict a choice recorded in `AGENTS.md`.

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| COM-01 | Chance per round, damage | A / (A + D), 1 hit point | Same | high | yes | – | – | closed (matches) |
| COM-02 | Combining defense bonuses | Multiplied in stages | Added, applied once | high | yes | high | pending | researched |
| COM-03 | Terrain bonus: ships, wheeled units | None | Same as other units | high | yes | medium | pending | researched |
| COM-04 | River bonus | From any side of a river tile | Only when attacked across the river (Civilopedia) | high | yes | high | pending | researched |
| COM-05 | Walls: city size | Every size (owner decision) | Size 6 or less (Civilopedia) | high | yes | high | pending | researched (owner decision) |
| COM-06 | Several defensive buildings | Added | Only the largest counts | high | yes | medium | pending | researched |
| COM-07 | Civil Defense | Land attackers only (owner decision) | Any attacker | high | yes | low | pending | researched (owner decision) |
| COM-08 | Coastal Fortress in unit combat | +50% against ships | None | high | yes | medium | pending | researched |
| COM-09 | Barricade | Missing | +100% (Civilopedia). The program may give 50% | high | yes | medium | pending | researched |
| COM-10 | Radar Tower | No bonus | +25% attack and defense within 2 tiles (Civilopedia) | high | yes | medium | pending | researched |
| COM-11 | Bonus against barbarians | 600, 200, then 0, human attackers only | 800, 400, 200, 100, 50, 25, 0, 0, attack and defense | high | yes | high | pending | researched |
| COM-12 | Great Wall against barbarians | Doubles final power, lost in Army battles | +100% added to the same sum | high | yes | low | pending | researched |
| COM-13 | Hit points by experience | 2, 3, 4, 5 plus type bonus | Same | high | yes | – | – | closed (matches) |
| COM-14 | Choosing the defender | Best odds against this attacker | Highest defense × fortified × hit points, kings last | high | yes | medium | pending | researched |
| COM-15 | Ships in port | Can defend the city | Cannot | high | yes | medium | pending | researched |
| COM-16 | Army strength | Bonus shrinks as members fall | Bonus fixed for the battle | high | yes | medium | pending | researched |
| COM-17 | Army with a Military Academy | Bonus ÷ 4 (owner decision) | "More effective" (Civilopedia). No effect found in the program | high | yes | medium | pending | researched (owner decision) |
| COM-18 | Army fighting order | Highest stat until out of hit points | Equal shares of the pool, ranked by stat × hit points | high | yes | low | pending | researched |
| COM-19 | When retreat is tested | When the unit would die | When it drops to 1 hit point, once per battle | high | yes | high | pending | researched |
| COM-20 | Retreat chance | own / (opponent + 50) | Same | high | yes | – | – | closed (matches) |
| COM-21 | Retreat from 1 hit point | Allowed (owner decision) | Never | high | yes | low | pending | researched (owner decision) |
| COM-22 | Armies and retreat | Never retreat (owner decision) | Can retreat, and fast units cannot retreat from them | high | yes | medium | pending | researched (owner decision) |
| COM-23 | Barbarians and retreat | Can retreat | Never | high | yes | low | pending | researched |
| COM-24 | Where a defender retreats | Any free neighbor | Directly away, then one step to each side | high | yes | medium | pending | researched |
| COM-25 | Attacker after a retreat | Stays (owner decision) | Moves in if no defender is left | high | yes | medium | pending | researched (owner decision) |
| COM-26 | Promotion chance | 1 in 2, 4, 8, with traits and barbarians | Same | high | yes | – | – | closed (matches) |
| COM-27 | Promotion after a failed roll | Nothing | The next win before your next turn always promotes | high | yes | medium | pending | researched |
| COM-28 | Healing in your own territory | 2 | 1 (Civilopedia) | high | yes | high | pending | researched |
| COM-29 | Ships at sea | Heal | Do not heal | high | yes | medium | pending | researched |
| COM-30 | Army healing | Same as one unit | A share of the Army's hit points | high | yes | medium | pending | researched |
| COM-31 | Healing in foreign territory | Battlefield Medicine only | Also with a treaty, and Armies always | high | yes | low | pending | researched |
| COM-32 | Attacks per turn | As many as moves allow | One, unless the unit has Blitz | high | yes | high | pending | researched |
| COM-33 | Moving in after a win | Blocked by any foreign unit left | Only a unit that can defend blocks it | high | yes | medium | pending | researched |
| COM-34 | Enslaving | Missing | 1 in 3 (Civilopedia) | high | yes | medium | pending | researched |
| COM-35 | Captured Settler | Stays a Settler | Becomes 2 Workers | high | yes | medium | pending | researched |
| COM-36 | Barbarian camp gold | For the last kill (owner decision) | For entering the camp | high | yes | low | pending | researched (owner decision) |
| COM-37 | Bombarding citizens, buildings, improvements | Attack × 10 against unscaled defense | Same scale on both sides | high | yes | high | pending | researched (our bug) |
| COM-38 | Coastal Fortress shot at ships | 8 against defense × 10 | Same scale, part of zones of control | high | yes | medium | pending | researched (our bug) |
| COM-39 | City bombardment target | 25% citizen, 25% building, 50% unit | Land and sea guns: units first. Aircraft: varies with the number of units | high | yes | high | pending | researched |
| COM-40 | Units hit per bombardment | Every unit in the open, one at random in a city | One: the strongest that can be damaged | high | yes | high | pending | researched |
| COM-41 | Shots from a damaged unit | Fewer | Full rate of fire | high | yes | medium | pending | researched |
| COM-42 | Walls against bombardment | Flat 8, also stop aircraft (owner decision) | 8 plus bonuses, towns only, not aircraft | high | yes | medium | pending | researched (owner decision) |
| COM-43 | Aqueduct, Hospital | Can be destroyed | Never | high | yes | medium | pending | researched |
| COM-44 | Ships in port, bombarded | No change | Chance to miss is halved | high | yes | low | pending | researched |
| COM-45 | Tile improvements | Protected by any unit, several can go per attack | Protected only by a unit that can be damaged, one success per attack | high | yes | medium | pending | researched |
| COM-46 | Move cost of bombarding | All moves | One move, once per turn | high | yes | low | pending | researched |
| COM-47 | Cruise Missile | Uses the city split and Walls | Three shots at the strongest unit | medium | part | medium | pending | researched |
| COM-48 | Defensive bombardment: shooter | First eligible, also from adjacent Fortresses | Strongest other unit on the tile, same land or sea class | high | yes | medium | pending | researched |
| COM-49 | Zones of control: who | Different units may cover each tile. Most ships exempt | One unit must touch both tiles. Ships included | high | yes | medium | pending | researched (owner decision) |
| COM-50 | Zones of control: chance | A / (A + 16 × D) | Same | high | yes | – | – | closed (matches) |
| COM-51 | Stealth attack | Missing | Submarines choose their target in a stack | high | yes | medium | pending | researched |
| COM-52 | Interception odds | 50%, 5% against stealth | Same | high | yes | – | – | closed (matches) |
| COM-53 | Order of air defenses | Fighters first | SAM, anti-air units, then fighters | high | yes | low | pending | researched |
| COM-54 | Anti-air and experience | Ignored | Experienced aircraft are harder to hit | high | yes | low | pending | researched |
| COM-55 | Air superiority order | Persists. Stealth Fighter allowed | Ends after one interception. Not Stealth Fighter | medium | part | low | pending | researched |
| COM-56 | Rebase range | 3 × operational range (owner decision) | 6 × (Civilopedia) | high | yes | medium | pending | researched (owner decision) |
| COM-57 | Precision strike | Stealth aircraft only (owner decision) | Also the F-15 (Civilopedia) | high | yes | low | pending | researched (owner decision) |
| COM-58 | Recon | Reveals 3 × 3, can be intercepted | Reveals 5 × 5, never intercepted | medium | part | low | pending | researched |

## Next areas

Culture flipping, then Great Leaders.
Leave AI behavior and map generation until last; they are far larger.
