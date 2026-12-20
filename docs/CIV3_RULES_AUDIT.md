# Civ III rules audit

Tracks each rule CivCraft takes from Civ III: what we do, what the original
does, what the owner decided and whether it is built. Evidence is in one file
per area. Method: [`CIV3_EXE_RESEARCH.md`](CIV3_EXE_RESEARCH.md).

**Only implement a row whose Decision is `match` or describes a change.** A
research result is not permission to change a rule. `AGENTS.md` stays the
authority until an approved change updates it.

The [coverage review](civ3-rules-audit/coverage-review.md) reconciles the
local research archive, the C3X inventory and follow-up readings. The
[final 13 entries](civ3-rules-audit/routine-review.md) resolve the remaining
entry-point questions and several disputed branches. A built row
tracks the stated change. Its scope may be narrower than the full stock rule.

## Columns

- **Confidence:** `high` is read directly from the BIQ or code. `medium`
  depends on an inferred field or condition. `none` is not researched.
- **Checked:** `yes` means a second agent derived the same result without seeing
  the first. `part` or `partly` means only key steps were looked at again. `no` means one
  reading. Anything but `yes` must be checked before a rule is built, unless the
  rule is stated in the BIQ or Civilopedia. The BIQ label identifies a direct data check.
- **Decision:** `pending`, `match`, `keep ours` or `later`. Only the owner sets it.
  On 2026-12-15 the owner set the default: match Civ III wherever the evidence is
  definite, even over an earlier decision. Custom systems stay unless the owner names them.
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
| ECO-01 | Optimal cities by map size | 14, 14, 17, 20, 28 | BIQ `WSIZ`: 14, 17, 20, 28, 36 | high | yes | high | match | built |
| ECO-02 | Corruption: distance term | distance / (1.5 × reference) | distance / reference | high | yes | high | match | built |
| ECO-03 | Corruption: Courthouse, Police Station | Halve distance, rank × 0.75 | Halve distance, + ¼ base optimal cities | high | yes | high | match | built |
| ECO-04 | Corruption: government class | No optimal city bonus; Democracy distance × ½ | Optimal city bonus by class; Democracy distance × ¾ | high | yes | high | match | built |
| ECO-05 | Corruption: Communism | No distance part, 2 × optimal cities | Distance fixed at ¼ of reference, 3 × optimal cities | high | yes | medium | match | built |
| ECO-06 | Corruption: no trade link to the capital | No effect | Distance × 1.25 | high | yes | medium | match | built |
| ECO-07 | Corruption: Commercial trait | +25 percentage points | + ¼ base, then × difficulty percent | high | yes | low | match | built |
| ECO-08 | Corruption: We Love the King Day (shields) | Rank × 0.75 | Halve distance, + ¼ base optimal cities | high | yes | low | match | built |
| ECO-09 | Corruption: AI optimal cities | Same as the human (owner decision) | Always Regent's 90%, plus a bonus from Monarch up | high | yes | high | match | built |
| ECO-10 | Corruption: cap | 90%, less 10 per building | Same | high | yes | – | – | closed (matches) |
| ECO-11 | Pollution: chance per point | 2% (owner decision) | 1% | high | yes | high | match | built |
| ECO-12 | Pollution: from citizens | 1 per citizen above 12, at most 1 with Mass Transit | Same | high | yes | – | – | closed (matches) |
| ECO-13 | Pollution: from buildings | Sum, at most 1 with a Recycling Center | Same | high | yes | – | – | closed (matches) |
| ECO-14 | Gold rush price | 4 per shield, double at zero shields | Same | high | yes | – | – | closed (matches) |
| ECO-15 | Research time limits | None | At least 4 turns, at most 50 | high | yes | high | match | built |
| ECO-16 | Food box, human | 20, 40, 60; a Granary keeps half | Same | high | yes | – | – | closed (matches) |
| ECO-17 | Unit upkeep in Anarchy | 1 gold per unit, none free | All units free (BIQ free units −1) | high | yes | high | match | built |
| ECO-18 | Specialist base yields | 1 luxury, 3 science, 2 gold, 1 corruption, 2 shields | BIQ `CTZN`: same | high | BIQ | – | – | closed (matches) |
| ECO-19 | Corruption: distance metric | Longer diagonal span | Longer span + half the shorter: 1.5 × ours due north, south, east or west | high | yes | high | match | built |
| ECO-20 | Corruption: city with a Forbidden Palace | No special cap | Loses at most 20% | high | yes | medium | match | built |
| ECO-21 | Pollution: which tile | Any eligible tile nearby, some sea included | A land tile a citizen of the city is working | high | yes | medium | match | built |
| ECO-22 | Population rush price | 20 shields per citizen | Same, double at zero shields, at most half the city | high | yes | high | match | built |
| ECO-23 | What cannot be rushed | Great Wonders, Wealth | Also Small Wonders, Palace, spaceship parts | high | yes | medium | match | built |
| ECO-24 | Rushing during disorder | Blocks units only | Blocks everything | high | yes | low | match | built |
| ECO-25 | Rush unhappiness, 2 or more citizens | All ends after 20 turns | One face fewer every 20 turns | high | yes | medium | match | built |
| ECO-26 | AI rush price | Full price | Discounted by difficulty and purpose | medium | yes | medium | match | built |
| ECO-27 | Research cost by difficulty | AI × cost factor (owner decision), human × 1 | Above Regent the human pays more, the AI the normal price | high | yes | high | match | built |
| ECO-28 | Leftover science | Carried over | Lost | high | yes | medium | match | built |
| ECO-29 | Food box, AI | Same as the human | Scaled by the difficulty cost factor | high | yes | high | match | built |
| ECO-30 | Surplus food on growth | Carried over | Lost | high | yes | medium | match | built |
| ECO-31 | City size with a Hospital | 16 (owner confirmed) | No limit below 255 | high | yes | high | match | built |
| ECO-32 | Fresh water instead of an Aqueduct | River on the tile or any of the 8 around it | River along an edge or through a corner of the city tile, or a lake of up to 20 tiles on or beside it | high | yes | medium | match | built |
| ECO-33 | Longevity | No extra citizen | Cities can grow by 2 | high | yes | low | match | built |
| ECO-34 | Resisters | Eat food | Eat nothing | high | yes | low | match | built |
| ECO-35 | Building upkeep in Communism | 1-gold buildings are free (from Freeciv) | Charged | high | yes | high | match | built |
| ECO-36 | Upkeep of captured units | Charged | Free | high | yes | medium | match | built |
| ECO-37 | Upkeep of buildings a wonder also grants | Charged | Free | high | yes | low | match | built |
| ECO-38 | Treasury cannot pay | At most one loss per turn | Can lose a building and a unit; none on Chieftain | high | yes | low | match | built |
| ECO-39 | What is lost when the treasury cannot pay | Random | Most expendable unit; never Aqueducts or Hospitals | medium | yes | low | match | built |
| ECO-40 | Specialists and city buildings | Output multiplied by buildings | Not multiplied | high | yes | high | match | built |
| ECO-41 | Specialists and wonders | Smith's and Shakespeare's add 1 each (from Freeciv) | No bonus | medium | yes | medium | match | built |
| ECO-42 | Specialists and content citizens | Each uses up one content citizen | Counted among workers only | high | yes | high | match | built |
| ECO-43 | Policeman order | After the cap | Before the cap | high | yes | low | match | built |
| ECO-44 | Policeman, Civil Engineer availability | Always | Nationalism, Replaceable Parts (BIQ) | high | BIQ | medium | match | built |
| ECO-45 | Civil Engineer shields | Added to the normal stock | Separate store that units cannot use | high | yes | low | match | built |
| ECO-46 | Specialists during disorder | Gold and science lost | Civilopedia: no revenue. The program still counts it | high | yes | low | keep ours | closed (Civilopedia) |
| ECO-47 | Pollution: citizen on the tile | Stays and works it | Taken off it | high | yes | low | match | built |
| ECO-48 | Rush unhappiness and luxuries | Luxuries cannot offset it | Offset one for one | high | yes | medium | match | built |
| ECO-49 | Yield of a polluted or cratered tile | Pollution halved it, craters had no effect | 1 less food, shield and commerce for each (Civilopedia; the program gives a polluted tile nothing) | high | yes | medium | match | built |
| ECO-50 | Roads on city tiles | None, so a city without a road does not pass a trade route on | Road on founding or transfer with a nonzero terrain bonus, rail with Steam Power (setter adds bits) | high | yes | medium | match | built |
| ECO-51 | Order of happy and content faces | Luxuries first, anger last | All happy and angry faces are added up, cancel against content faces, then citizens change | high | yes | high | match | built |
| ECO-52 | Food in disorder | Surplus lost, shortage applies | No change either way | high | yes | medium | match | built |
| ECO-53 | Food after shrinking a size class | Kept up to the new box | At most half the new box with a Granary, otherwise none | high | yes | low | match | built |
| ECO-54 | Food of a captured city | Kept, up to the new box | Set to 0 | high | yes | low | match | built |
| ECO-55 | Hospital without an Aqueduct | Grows past 12 | Still needs an Aqueduct or fresh water | high | yes | low | match | built |
| ECO-56 | Draft anger | Each citizen's ends on its own | One timer, as for rushing: 20 turns per citizen, one face fewer every 20 turns | high | yes | medium | match | built |
| ECO-57 | Draft and rush anger on capture | Kept | Halved toward zero on involuntary transfer unless both sides are human | high | yes | low | match | built |
| ECO-58 | Rushing in the founding turn, or twice in a turn | Refused | Both allowed. After a rush, the city cannot switch to a wonder, the Palace or a spaceship part | high | yes | low | match | built |
| ECO-59 | Switching production | Half the shields lost between units, improvements and wonders; switching back restores them (owner decision) | Stored shields are cut to the new item's cost, whatever its kind. Nothing is restored | high | yes | high | match | built |
| ECO-60 | Shields above an item's cost | Emptied when it is finished, but a turn's income is not capped | Emptied, and income stops at the cost | high | yes | high | match | built |
| ECO-61 | Shields from forest, disbanding, a sale, a rush or a Leader | No forest shields. Disbanding gives half the cost, uncapped. Only a rush or a Leader limits a switch | Capped refunds. Forest, disband and hurry restrict switches above one shield until completion. Recycling sales leave the mark unchanged | high | yes | medium | match | built |
| ECO-62 | Splitting a city's commerce | Leftovers go to the share with the largest remainder | Science and luxury round to the nearest, science first, and gold gets the rest | high | yes | medium | match | built |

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

On 2026-12-15 the owner approved matching Civ III on every row with definite evidence
from the program, including those. [COM-17](civ3-rules-audit/production-and-academy.md#com-17-military-academy)
has a confirmed executable result. Only the size of the benefit promised
by the higher-priority Civilopedia stays pending. COM-09 follows the
Civilopedia, which outranks the program.

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| COM-01 | Chance per round, damage | A / (A + D), 1 hit point | Same | high | yes | – | – | closed (matches) |
| COM-02 | Combining defense bonuses | Multiplied in stages | Added, applied once | high | yes | high | match | built |
| COM-03 | Terrain bonus: ships, wheeled units | None | Same as other units | high | yes | medium | match | built |
| COM-04 | River bonus | From any side of a river tile | Only when attacked across the river (Civilopedia) | high | yes | high | match | built |
| COM-05 | Walls: city size | Every size (owner decision) | Size 6 or less (Civilopedia) | high | yes | high | match | built |
| COM-06 | Several defensive buildings | Added | Only the largest counts | high | yes | medium | match | built |
| COM-07 | Civil Defense | Land attackers only (owner decision) | Any attacker | high | yes | low | match | built |
| COM-08 | Coastal Fortress in unit combat | +50% against ships | None | high | yes | medium | match | built |
| COM-09 | Barricade | Missing | +100% (Civilopedia). The program may give 50% | high | yes | medium | match | built |
| COM-10 | Radar Tower | No bonus | +25% attack and defense within 2 tiles (Civilopedia) | high | yes | medium | match | built |
| COM-11 | Bonus against barbarians | 600, 200, then 0, human attackers only | 800, 400, 200, 100, 50, 25, 0, 0, attack and defense | high | yes | high | match | built |
| COM-12 | Great Wall against barbarians | Doubles final power, lost in Army battles | +100% added to the same sum | high | yes | low | match | built |
| COM-13 | Hit points by experience | 2, 3, 4, 5 plus type bonus | Same | high | yes | – | – | closed (matches) |
| COM-14 | Choosing the defender | Best odds against this attacker | Highest defense × fortified × hit points, kings last | high | yes | medium | match | built |
| COM-15 | Ships in port | Can defend the city | Cannot | high | yes | medium | match | built |
| COM-16 | Army strength | Bonus shrinks as members fall | Bonus fixed for the battle | high | yes | medium | match | built |
| COM-17 | Army with a Military Academy | Bonus ÷ 4 (owner decision) | Direct combat adds the sum ÷ 6 either way. Civilopedia promises a benefit of unspecified size | high | yes | medium | pending | built (owner estimate retained for the Civilopedia benefit) |
| COM-18 | Army fighting order | Highest stat until out of hit points | Equal shares of the pool, ranked by stat × hit points | high | yes | low | match | built |
| COM-19 | When retreat is tested | When the unit would die | When it drops to 1 hit point, once per battle | high | yes | high | match | built |
| COM-20 | Retreat chance | own / (opponent + 50) | Same | high | yes | – | – | closed (matches) |
| COM-21 | Retreat from 1 hit point | Allowed (owner decision) | Never | high | yes | low | match | built |
| COM-22 | Armies and retreat | Never retreat (owner decision) | Can retreat, and fast units cannot retreat from them | high | yes | medium | match | built |
| COM-23 | Barbarians and retreat | Can retreat | Never | high | yes | low | match | built |
| COM-24 | Where a defender retreats | Any free neighbor | Directly away, then one step to each side | high | yes | medium | match | built |
| COM-25 | Attacker after a retreat | Stays (owner decision) | Moves in if no defender is left | high | yes | medium | match | built |
| COM-26 | Promotion chance | 1 in 2, 4, 8, with traits and barbarians | Same | high | yes | – | – | closed (matches) |
| COM-27 | Promotion after a failed roll | Nothing | The next win before your next turn always promotes | high | yes | medium | match | built |
| COM-28 | Healing in your own territory | 2 | 1 (Civilopedia) | high | yes | high | match | built |
| COM-29 | Ships at sea | Heal | Do not heal | high | yes | medium | match | built |
| COM-30 | Army healing | Same as one unit | A share of the Army's hit points | high | yes | medium | match | built |
| COM-31 | Healing in foreign territory | Battlefield Medicine only | Also with a treaty, and Armies always | high | yes | low | match | built |
| COM-32 | Attacks per turn | As many as moves allow | One, unless the unit has Blitz | high | yes | high | match | built |
| COM-33 | Moving in after a win | Blocked by any foreign unit left | Only a unit that can defend blocks it | high | yes | medium | match | built |
| COM-34 | Enslaving | Missing | 1 in 3 (Civilopedia) | high | yes | medium | match | built |
| COM-35 | Captured Settler | Stays a Settler | Becomes 2 Workers | high | yes | medium | match | built |
| COM-36 | Barbarian camp gold | For the last kill (owner decision) | For entering the camp | high | yes | low | match | built |
| COM-37 | Bombarding citizens, buildings, improvements | Attack × 10 against unscaled defense | Same scale on both sides | high | yes | high | match | built |
| COM-38 | Coastal Fortress shot at ships | 8 against defense × 10 | Same scale, part of zones of control | high | yes | medium | match | built |
| COM-39 | City bombardment target | 25% citizen, 25% building, 50% unit | Land and sea guns: units first. Aircraft: varies with the number of units | high | yes | high | match | built |
| COM-40 | Units hit per bombardment | Every unit in the open, one at random in a city | One: the strongest that can be damaged | high | yes | high | match | built |
| COM-41 | Shots from a damaged unit | Fewer | Full rate of fire | high | yes | medium | match | built |
| COM-42 | Walls against bombardment | Flat 8, also stop aircraft (owner decision) | 8 plus bonuses, towns only, not aircraft | high | yes | medium | match | built |
| COM-43 | Aqueduct, Hospital | Can be destroyed | Never | high | yes | medium | match | built |
| COM-44 | Ships in port, bombarded | No change | Chance to miss is halved | high | yes | low | match | built |
| COM-45 | Tile improvements | Protected by any unit, several can go per attack | Protected only by a unit that can be damaged, one success per attack | high | yes | medium | match | built |
| COM-46 | Move cost of bombarding | All moves | One move, once per turn | high | yes | low | match | built |
| COM-47 | Cruise Missile | Uses the city split and Walls | Three shots at the strongest unit | high | yes | medium | match | built |
| COM-48 | Defensive bombardment: shooter | First eligible, also from adjacent Fortresses | Strongest other unit on the tile, same land or sea class | high | yes | medium | match | built |
| COM-49 | Zones of control: who | Different units may cover each tile. Most ships exempt | One unit must touch both tiles. Ships included | high | yes | medium | match | built |
| COM-50 | Zones of control: chance | A / (A + 16 × D) | Same | high | yes | – | – | closed (matches) |
| COM-51 | Stealth attack | Missing | Submarines choose their target in a stack | high | yes | medium | match | built |
| COM-52 | Interception odds | 50%, 5% against stealth | Same | high | yes | – | – | closed (matches) |
| COM-53 | Order of air defenses | Fighters first | SAM, anti-air units, then fighters | high | yes | low | match | built |
| COM-54 | Anti-air and experience | Ignored | Experienced aircraft are harder to hit | high | yes | low | match | built |
| COM-55 | Air superiority order | Persists. Stealth Fighter allowed | Uses all moves to set, ends after one interception. Not Stealth Fighter | high | yes | low | match | built |
| COM-56 | Rebase range | 3 × operational range (owner decision) | 6 × (Civilopedia) | high | yes | medium | match | built |
| COM-57 | Precision strike | Stealth aircraft only (owner decision) | Also the F-15 (Civilopedia) | high | yes | low | match | built |
| COM-58 | Recon | Reveals 3 × 3, can be intercepted | Reveals 5 × 5, never intercepted | high | yes | low | match | built |
| COM-59 | Barricade and movement | Missing | Entering a foreign one ends the move, unless the unit has right of passage (Civilopedia) | high | yes | medium | match | built |
| COM-60 | Recon: which aircraft | Bombers can, Helicopters cannot | The reverse (BIQ) | high | BIQ | low | match | built |
| COM-61 | Luxuries and war weariness | Cannot offset it (owner decision) | Offset it one for one | high | yes | high | match | built |
| COM-62 | War weariness: amount | By turns at war | Points per enemy from losses, captures and troops abroad. None to 30, half to 60, full to 120, then double | high | yes | high | match | built |
| COM-63 | War happiness, enemy citizens | None | Being attacked gives happy faces. Each citizen of an enemy nation costs one | high | yes | medium | match | built |
| COM-64 | Pillage after combat | No attack gate or Army exemption | Blitz required after attack. Ordinary Army pillage is free. Barricades exhaust | high | yes | medium | match | built |
| COM-65 | Bombardment craters | Absent | PRTO flag and final improvement removed | high | yes | medium | match | built |
| COM-66 | Lethal bombardment credit | No rank or Leader roll | Promotion below Elite, otherwise eligible land units roll at defensive odds | high | yes | medium | match | built |

## Culture

Evidence: [`civ3-rules-audit/culture.md`](civ3-rules-audit/culture.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| CUL-01 | City flipping: chance | Missing (deferred by owner decision) | Rival citizens, resisters and nearby tiles, scaled by culture and capital distance | high | yes | high | match | built |
| CUL-02 | City flipping: garrison | Missing | Each land combat unit cancels 1 point, whatever its strength. Enough units make it impossible | high | yes | high | match | built |
| CUL-03 | City flipping: immunity | Missing | 1 turn after conquest, 10 after founding, a flip or a trade, shared with nearby foreign cities | high | yes | medium | match | built |
| CUL-04 | City flipping: units, buildings | Missing | Owner's units destroyed, culture buildings and stores lost, one free defender | high | yes | high | match | built |
| CUL-05 | City flipping: choice | Missing | The receiver can refuse. The owner has no say | high | yes | medium | match | built |
| CUL-06 | City flipping: game option | Missing | Can be turned off | high | yes | low | match | built |
| CUL-07 | Resistance: start | 25, 50 or 75% by culture | 40 to 90% by culture, adjusted by government, only at war | high | yes | high | match | built |
| CUL-08 | Resistance: end | (Attack + defense) × 10%, up to 90% | 20 to 70% per unit by culture, adjusted by government | high | yes | high | match | built |
| CUL-09 | Resistance after peace | Ends at once | Ends (Civilopedia). Program: still needs a unit | medium | yes | low | – | closed (matches the Civilopedia) |
| CUL-10 | Assimilation | 5% per city per turn, no conditions | 1 to 4% per citizen by government, with conditions | high | yes | medium | match | built |
| CUL-11 | Citizen lost with population | Foreign citizens first | Random | high | yes | low | match | built |
| CUL-12 | Conquering a size 1 city | Always destroyed | Destroyed only if its citizen is the loser's and its culture is under 10 | high | yes | medium | match | built |
| CUL-13 | Culture while mobilized | Halved, rounded down | Halved per building, rounded up | high | yes | low | match | built |
| CUL-14 | Culture in Anarchy, Fascism | No effect | None in Anarchy. None under Fascism in mostly foreign cities | high | yes | medium | match | built |
| CUL-15 | Border levels | 10, 100, 1,000, 10,000 | Also 20,000 (Civilopedia). Program: 100,000 | high | yes | low | match | built |
| CUL-16 | Border size | 9, 21, 45, 77, 117 tiles (owner decision) | 9, 21, 37, 61, 89, 137 | high | yes | high | match | built |
| CUL-17 | Borders at sea | Claims all water (owner decision) | Ocean only within the first 21 tiles. Coast and Sea like land | high | yes | medium | match | built |
| CUL-18 | Contested tiles | Exact distance, then culture | Distance band, then city culture, then older city | high | yes | medium | match | built |
| CUL-19 | City culture after a transfer | Wiped | Kept for each nation | high | yes | medium | match | built |
| CUL-20 | Age bonus after recapture | Lost (owner decision) | Great wonders keep it for the original builder | high | yes | low | match | built |
| CUL-21 | Other buildings on capture | 10% lost (owner decision) | 25% lost, only if the captor has no citizens there. Never Aqueduct or Hospital | high | yes | low | match | built |
| CUL-22 | Propaganda: government table | Read backwards | Spy's row, target's column | high | yes | medium | match | built |
| CUL-23 | Propaganda: disorder, celebration | No effect (custom espionage) | +10 and −10, at most 95% | high | yes | low | match | built |
| CUL-24 | Gaps between borders | Left unclaimed | A land, Coast or Sea tile between two opposite tiles of one nation joins it | high | yes | medium | match | built |
| CUL-25 | Gold from a captured city | Random by size | Share of the treasury: all for the last city | high | yes | medium | match | built |
| CUL-26 | Barbarians entering a city | Random loss (owner decision) | Fixed order: defense building, shields, citizen, gold | high | yes | low | match | built |
| CUL-27 | Culture from buildings a wonder supplies | None | Base value, never doubled | high | yes | medium | match | built |
| CUL-28 | Citizen lost on conquest | Always 1 | None if the captor has citizens or culture there | high | yes | medium | match | built |

## Great Leaders, Armies and Golden Ages

Evidence: [`civ3-rules-audit/leaders.md`](civ3-rules-audit/leaders.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LEA-01 | Military Leader: odds | 1 in 16, 1 in 12 with the Heroic Epic, half when defending | Same | high | yes | – | – | closed (matches) |
| LEA-02 | Military Leader: weak victims | None from a loser under half the winner's strength (owner decision) | Strength does not matter | high | yes | medium | match | built |
| LEA-03 | Military Leader: other Leaders | Only a living Military Leader blocks | Any living Leader blocks | high | yes | low | match | built |
| LEA-04 | Military Leader: where | The winner's tile | Victim tile after an attack with at most one defender of the matching class | medium | yes | low | match | built |
| LEA-05 | Scientific Leader: odds | 3%, 5% with the trait, first in the world | Same | high | yes | – | – | closed (matches) |
| LEA-06 | Scientific Leader: limit | One at a time (owner decision) | None | high | yes | low | match | built |
| LEA-07 | Scientific Leader: no capital | Appears in another city | None | high | yes | low | match | built |
| LEA-08 | Leader names | None | From the nation's list, in order | high | yes | low | match | built |
| LEA-09 | Leaders and Great Wonders | Scientific only | Same | high | yes | – | – | closed (matches) |
| LEA-10 | Leaders and spaceship parts | Refused | Both can finish them | high | yes | low | match | built |
| LEA-11 | AI Military Leader on a Great Wonder | Refused | Refused (Civilopedia). The program's AI ignores the rule | high | yes | – | – | closed (matches the Civilopedia) |
| LEA-12 | Forming an Army | One per four cities | Same | high | yes | – | – | closed (matches) |
| LEA-13 | Age of Science | Missing | +25% science for 20 turns, started in the capital (Civilopedia) | high | yes | high | match | built |
| LEA-14 | Army capacity and members | 3, or 4 with the Pentagon | Same | high | yes | – | – | closed (matches) |
| LEA-15 | Army movement | Slowest member + 1 | Same | high | yes | – | – | closed (matches) |
| LEA-16 | Army on a ship | 1 slot | 1 slot, plus 1 for each member | high | yes | medium | match | built |
| LEA-17 | Heroic Epic, Military Academy | An elite unit for the Epic, only a technology for the Academy | A battle won by an Army | high | yes | medium | match | built |
| LEA-18 | Pentagon | Three Armies | Same | high | yes | – | – | closed (matches) |
| LEA-19 | Golden Age: unique unit in an Army | Does not count | Counts when that member wins | high | yes | low | match | built |
| LEA-20 | Golden Age: wonders | Cover all traits, captured ones count | Same | high | yes | – | – | closed (matches) |
| LEA-21 | Golden Age: length | 20 turns, once | Same | high | yes | – | – | closed (matches) |
| LEA-22 | Golden Age: city tile | No bonus | None (Civilopedia). Program: bonus | medium | yes | – | – | closed (matches the Civilopedia) |

## Governments

Evidence in [Government rules](civ3-rules-audit/governments.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| GOV-01 | Anarchy duration | 2 plus one draw of 1–4 and one turn per four cities up to three | 2 plus two draws of 0–2 and up to three turns scaled by optimal cities under Anarchy | high | yes | high | match | built `59eddd6e` |
| GOV-02 | Religious transition | Two turns subject to the AI cap | Two turns before any cap | high | yes | medium | match | built `59eddd6e` |
| GOV-03 | AI transition limit | One turn on Sid | One means immediate selection. Other nonzero DIFF limits cap the duration | high | yes | medium | match | built `59eddd6e` |
| GOV-04 | Celebration | Ties allowed, prior happiness required | Strict majority among happy and content, evaluated before growth | high | yes | medium | match | built `a261020d` |
| GOV-05 | Celebration commerce | Extra commerce in Republic and Democracy | Only the ordinary government bonus | high | yes | high | match | built `a261020d` |
| GOV-06 | Agricultural center food | Penalty even beside fresh water | Fresh water exempts center food from the government penalty | high | yes | medium | match | built `46b25836` |
| GOV-07 | Forced resettlement | Only on cultural conversion | On adopting Fascism and every incoming city transfer, 1/2/3 by size tier | high | yes | high | match | built `73160c92`, `846dbcf9` |
| GOV-08 | Democratic collapse from war | Missing | High weariness class and signed average above 90 per living contact | high | yes | high | match | built `953daec9` |
| GOV-09 | Local disorder overthrow | Third consecutive turn in Republic or Democracy | Civilopedia allows overthrow but gives no threshold; read twice, the program has no such rule | high | yes | high | keep ours | closed 2026-12-16: the Civilopedia outranks the program, the number stays ours |
| GOV-13 | Mob during lasting disorder | Missing | From the second turn, 20% (8% at size 6 or less) to lose a building | high | yes | medium | match | built 2026-12-16 |
| GOV-10 | Mobilization | Allowed in Anarchy; no shields, no limits on buildings; ends on peace | Not in Anarchy; +1 shield on producing tiles while building a fighting unit; only military improvements, Wealth, the United Nations and spaceship parts; also ends when an enemy is destroyed | high | yes | medium | match | built |
| GOV-11 | Who can be drafted | Five units, else always a Spearman; disorder, resisters and nationality ignored | The best defender of eleven units the city can build, or no draft; none in disorder, with a resister or without a citizen of our own. Starts with full movement | high | yes | medium | match | built |
| GOV-12 | Martial law | Every military unit, resisters or not | Units with an attack or a defense, and none while a citizen resists | high | yes | medium | match | built |

## Workers and terrain

Evidence in [Workers and terrain](civ3-rules-audit/workers.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| WRK-01 | Land job cost | Fixed job times | TFRM points times terrain movement cost | high | yes | high | match | built `06ae89b3` |
| WRK-02 | Worker output | Intermediate rounding | Multiply government rate, traits, tech, nationality and strength before truncating | high | yes | high | match | built `06ae89b3` |
| WRK-03 | Railroad | Road plus advance | Also need connected Iron and Coal | high | yes | high | match | built `a0edb7b0` |
| WRK-04 | Clearing a forest | Repeatable ten shields at any distance | First clearing only, eligible owned city in native order across 20 work tiles | high | yes | high | match | built `28abc439` |
| WRK-05 | Colonies | Road timer, Worker survives | Visible resource, immediate founding consumes Worker, borders absorb | high | yes | high | match | built `3c132646` |
| WRK-06 | Strategic placement | Rounded players × ratio / 80 | Configured players times ratio, truncate then apply habitat weight | high | yes | high | match | built `c832dd4e` |
| WRK-07 | Depletion | Every turn | Once per five turns before increment | high | yes | high | match | built `aef67282` |
| WRK-08 | Replacement | Uniform suitable empty site | Remove colony, prefer worked then owned then global, respect deposit spacing | high | yes | medium | match | built `fa8c5c66` |
| WRK-09 | Crater cleanup | Unsupported | Clear Damage after pollution, 24 points | high | yes | medium | match | built `a0edb7b0` |
| WRK-10 | Roads on riverbanks | Engineering to build | No advance, Engineering enables bridging | high | yes | high | match | built `4c23b387` |
| WRK-11 | Unbridged river | Spend remaining movement | Pay normal terrain cost | high | yes | high | match | built `4c23b387` |
| WRK-12 | Terrain beneath forests | Always Plains | Grassland, Plains or Tundra | high | yes | medium | match | built `4c23b387` |

## Diplomacy and trade

Evidence in [Diplomacy and trade](civ3-rules-audit/diplomacy.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| DIP-01 | Treaty advances | Promisor, Writing for passage | Either side, Map Making for passage | high | yes | high | match | built `18f6a38a` |
| DIP-02 | Alliance | Both could be at peace with target | At least one partner at war | high | yes | high | match | built `18f6a38a` |
| DIP-03 | Recurring gold | 15 incoming, 20 outgoing | 18 times payable income, reserve for computer payers | high | yes | high | match | built `18f6a38a` |
| DIP-04 | Introductions and maps | Incomplete advance checks | Printing Press and Navigation respectively | high | yes | medium | match | built `18f6a38a` |
| DIP-05 | Contact value | Fixed estimate | Cities, advance lead and common intermediaries | medium | yes | medium | match | built `18f6a38a` |
| DIP-06 | Attitude and reputation | Trust that drifts, and grievances | A score from 19 fading counts a pair and the present state; only the victim holds a broken deal | high | yes | high | match | built |
| DIP-07 | Technology prices | Advisor premium, allied discount | Recipient evaluation with BIQ unlocks and remaining research | high | yes | high | match | built `7f481c5d` |
| DIP-08 | Cities | Forecast and founder multipliers | Sum both valuations using population, goods and wonders | high | yes | high | match | built `29968bce` |
| DIP-09 | Workers | Two gold per shield | Sum nationality values, hardship discount and AI seller factor | high | yes | medium | match | built `532cf1f3` |
| DIP-10 | Maps | City, trust and policy weights | Weighted new terrain and current overlay changes | high | yes | medium | match | built `d4b01833` |
| DIP-11 | Luxury price | Unrest and connected cities | Marginal Marketplace faces, scarcity and empire size | high | yes | medium | match | built `32791037` |
| DIP-12 | Strategic price | Flat 200 per unit type | Weighted nationwide uses, era, city count and scarcity | high | yes | high | match | built `32791037` |
| DIP-13 | Who undertakes a trade embargo | Only the giver in a one-sided offer | Both signatories (Civilopedia, GCON_Agreements) | high | yes | high | match | built |

## Villages

Evidence in [Villages](civ3-rules-audit/villages.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| VIL-01 | Reward odds | Fixed Freeciv weights | Difficulty and Expansionist table with rerolls | high | yes | high | match | built `c88508a2` |
| VIL-02 | Rewards | Combined settlements, variable gold and full map | Separate city and Settler, 25/50 gold, sampled map | high | yes | high | match | built `c88508a2` |
| VIL-03 | Hostile result | Camp and raiders | Up to three Warriors, no camp | high | yes | medium | match | built `c88508a2` |
| VIL-04 | Choice of advance | Cost heuristic | First minimum recipient value plus 0–99 in TECH order | high | yes | medium | match | built `7f481c5d` |
| VIL-05 | Mercenaries | Archer, Knight or Musketman | Cyclic PRTO order, availability and aggregate count | high | yes | medium | match | built `c0fc93bd` |
| VIL-06 | Advance eligibility | Available Ancient tech | Four levels or current fallback | high | yes | low | match | built `c0fc93bd` |

## Barbarian camps

Evidence in [Barbarian camps](civ3-rules-audit/camps.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| CAMP-01 | Ordinary raids | Turn 60 onset | Two cities per living nation, one chance in eight under caps | high | yes | high | match | built `c88508a2` |
| CAMP-02 | Replenishment | One Warrior, wider spacing, sites beside borders | Two Warriors, attempt one camp below nation count, distance from camps, borders and soldiers by map size | high | yes | high | match | built |
| CAMP-04 | Tribal experience | Regular | Conscript for camps, uprisings, hostile Warriors and mercenaries including both naval spawns | high | yes | high | match | built `af11a8a6` |
| CAMP-03 | Era uprisings | Random raids | Second entrant, eight Horsemen per activity per camp | high | yes | high | match | built `c88508a2` |

## Units

Evidence in [Units](civ3-rules-audit/units.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| UNT-01 | Upgrade facilities | None required | Class training facility required | high | yes | high | match | built `43e943c5` |
| UNT-02 | Upgrade price | Human rate for everyone | Adjusted costs, Leonardo, then AI discount | high | yes | high | match | built `43e943c5` |
| UNT-03 | Rank and movement | Keep rank and scaled movement | Veteran ceiling and spent movement | high | yes | medium | match | built `43e943c5` |
| UNT-09 | Health after an upgrade | Damage kept in proportion | Full health (`0x5cf2e0–0x5cf4f6`) | high | yes | medium | match | built |
| UNT-10 | Resources for an upgrade | Ignored | Linked to the city, as for building the unit | high | yes | high | match | built |
| UNT-11 | Upgrade all | Single-unit quotes and commands | Check full eligible cost before confirmation, recheck each in slot order locally | high | yes | medium | match | built |
| UNT-04 | Military training | Veteran by class | Same | high | yes | – | – | closed |
| UNT-05 | Early ship losses | Ocean protection included Sea | Separate safety flags, same half or quarter chance | high | yes | low | match | built `43e943c5` |
| UNT-06 | City losses | All cities halved and buildings rolled | Center only, neighbors lose one, growth buildings spared | high | yes | high | match | built `49d1ecb1` |
| UNT-07 | Unit outcomes | Half survive | Eligible units survive one in three | high | yes | high | match | built `49d1ecb1` |
| UNT-08 | SDI wonder | Per nation and extra tactical roll | One three-in-four roll | high | yes | medium | match | built `49d1ecb1` |

## Victory and score

Evidence in [Victory and score](civ3-rules-audit/victory.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| VIC-01 | Domination | 66 percent, land only | 70 percent of both shares by Civilopedia, count Coast | high | yes | high | match | built `6b617f60` |
| VIC-02 | Score | All citizens and all water | Mood weights and land plus Coast | high | yes | high | match | built `6b617f60` |
| VIC-03 | Ranking | Truncated average | Compare before rounding | high | yes | medium | match | built `6b617f60` |
| VIC-04 | UN elections | 11 turns, up to three candidates | Same by countdown and Civilopedia | high | yes | – | – | closed |
| VIC-05 | Conquest and culture | Survivor, city or double national threshold | Same in stock games | high | yes | – | – | closed |
| VIC-06 | Spaceship | Launch | Civilopedia requires launch | high | yes | – | – | closed |
| VIC-07 | Early bonus and titles | No bonus, local titles | Winner adds remaining years × difficulty multiplier, title every 250 points | high | yes | medium | match | built `adbe28ba` |
| VAL-01 | Content laborers | DIFF, AI Regent | Same | high | yes | – | – | closed |
| VAL-02 | Specialist yields | 1 face, 3 research, 2 gold | Same | high | yes | – | – | closed |
| VAL-03 | Plague | Disabled | Base GAME plague byte zero. Six installed scenarios enable it | high | yes | medium | keep ours | closed |

## AI and map generation

Evidence in [AI and map generation](civ3-rules-audit/ai-map.md).

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AI-01 | Government selection | Custom situational policy | GOVT scoring and delayed reviews | high | yes | high | match | built |
| AI-02 | First build | Warrior | Cheapest legal offensive or defensive unit under founding conditions | high | yes | medium | match | built `57e78b74` |
| AI-03 | General production | Staged advisors | Scored contest and cheapest fighter shortcut checked under LAT-19 | high | yes | high | match | built as LAT-19 |
| AI-04 | Concurrent wonder orders | Checks completed wonders | Strict AI selection excludes a matching Great or Small Wonder in any own current order or queue | high | yes | high | match | built |
| AI-05 | SDI production score | Counts live human nuclear units by role | Counts live units plus current orders, taking separate human maxima for finite and infinite range | high | yes | medium | match | built |
| AI-06 | Spare defender choosing an empty city | Early search for enemy cities in current moves, own shortages later | First look up to three turns away, with eligible own cities preferred to hostile ones | high | yes | high | match | built |
| AI-07 | Spare defender exploration | No exploration step in the spare defender routine | Before retreat, respect the shared quota and persistent exhaustion by owner and region | high | yes | medium | match | built |
| AI-08 | Warship demand | Halve base in conflict, count all afloat bonuses | Halve base in peace, filter extra afloat counts | high | yes | medium | match | built |
| AI-09 | Unit score under financial pressure | Zero upkeep, remaining turns, selected role | No spare support, full estimate above minimum, exempt by strategy bits | high | yes | medium | match | built |
| MAP-01 | Configured players | Genesis seat count | Normalized occupied slots | high | yes | high | match | built `c832dd4e` |
| MAP-02 | Geography and climate | Genesis fields, the default by the owner's choice | Fractal percentiles, age and latitude | high | yes | high | option | built as `--map-generator civ3` |
| MAP-03 | Starting sites | Genesis spacing and relocation | Every tile by score in random order of equals, eight passes with relaxed spacing and size; a nation without a place is left out | high | yes | high | match | built |
| MAP-04 | Start exclusions | Fallback could erase villages | Reject villages and outer rows even on the final pass | high | yes | medium | match | built `39c19007` |

## Environment, first contact and sight

Evidence: [`civ3-rules-audit/environment.md`](civ3-rules-audit/environment.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ENV-01 | Global warming | Dirty tiles over a threshold for three turns, nuclear winter | Pollution points + (nuclear events)², a few rolls each turn, no winter | high | yes | high | match | built |
| ENV-02 | Volcanoes | 80% warned, half the land around struck, a city loses a third | 75% warned, up to three tiles struck, a city is razed | high | yes | medium | match | built |
| ENV-03 | Nuclear Plant meltdown | 50% in disorder, a full nuclear blast | 10%, half the citizens, polluted land around it | high | yes | medium | match | built |
| ENV-04 | Disease | 0.5% per tile, two deaths; units 2% | (size + 1)/512 per tile, two deaths or more; units 0.1% | high | yes | medium | match | built |
| ENV-05 | Wall Street | On the closing treasury, while five exchanges stand | On the opening treasury, no recount | high | yes | low | match | built |
| ENV-06 | First contact | On seeing a unit or city | On seeing a unit, or a unit beside their territory | high | yes | low | match | built |
| ENV-07 | Sight | One step, two from Mountains | Terrain decides the second step | high | yes | high | match | built |
| ENV-08 | Airfields and Outposts | Airstrip then Airbase, unowned, Worker survives; no Outposts | One owned Airfield that changes hands; Outposts see 2 to 4 tiles; both use up the Worker | high | yes | medium | match | built |

## Movement

Evidence: [`civ3-rules-audit/movement.md`](civ3-rules-audit/movement.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MOV-01 | Foreign roads and railroads | Closed only by a nation at war with us | Closed in any foreign land without Right of Passage (Civilopedia) | high | yes | high | match | built |
| MOV-02 | Damage and movement | A hurt unit lost moves in proportion | No effect | high | yes | high | match | built |
| MOV-03 | Landing from a ship at sea | One move | Every move left | high | yes | high | match | built |
| MOV-04 | Starting a turn on a Mountain | One move fewer without a road | No effect | high | yes | medium | match | built |
| MOV-05 | Ship bonuses | Great Lighthouse and Magellan add up; Nuclear Power +1 | Either wonder +1, never both; nothing from Nuclear Power | high | yes | medium | match | built |
| MOV-06 | Keshik, Chasqui Scout | Pay for Hills and Mountains | Cross both as open ground (BIQ, Civilopedia) | high | yes | medium | match | built |
| MOV-07 | Wheeled units on rough ground | A road on the tile entered, or a Fort, Fortress or Barricade | A road on both tiles, or their own city | high | yes | low | match | built |
| MOV-08 | Airlifts | Any city receives, and its own lift is spent | Both cities need an Airport; only the departure is spent | high | yes | medium | match | built |
| MOV-09 | Paradrops | From any city, keeps its moves, takes an empty enemy city | From an Airport or Airfield before moving, no moves left, lost on any foreign city | high | yes | medium | match | built |
| MOV-10 | Airlifts by Airfield | Missing | An Airfield sends one unit a turn and receives any number | high | yes | low | match | built |

## Wonders

Evidence: [`civ3-rules-audit/wonders.md`](civ3-rules-audit/wonders.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| WON-01 | SETI Program | No effect | +100% science in its city | high | yes | medium | match | built |
| WON-02 | Iron Works | No effect on shields | +100% shields in its city | high | yes | high | match | built |
| WON-03 | Cure for Cancer | 2 luxury a city | One content citizen a city | high | yes | low | match | built |
| WON-04 | Tourist attractions | Missing | Old Great Wonders add 2 to 14 commerce to their city | high | yes | high | match | built |
| WON-05 | Theory of Evolution | The two cheapest advances | The advance under research, then the next in the list | high | yes | medium | match | built |
| WON-06 | Great Library | Any advance two met nations know | Also of a reached era with its prerequisites known | high | yes | medium | match | built |
| WON-07 | Zeus and Knights Templar clocks | A missed unit is lost for five turns | The full clock waits for the resource | high | yes | low | match | built |
| WON-08 | Forbidden Palace | 8 cities | Half the map's optimal number (10 on a standard map) | high | yes | medium | match | built |
| WON-09 | Secret Police HQ | Any government | Communism only | high | yes | low | match | built |
| WON-10 | Strategic Missile Defense | One SAM Battery in its city | Also five in the nation | high | yes | low | match | built |
| WON-11 | Where the Iron Works goes | Iron and Coal connected | Both inside the city radius | high | yes | medium | match | built |
| WON-12 | Culture a turn | The printed manual for nine buildings (owner decision) | The BIQ values | high | yes | medium | match | built |

## Trade network

Evidence: [`civ3-rules-audit/trade.md`](civ3-rules-audit/trade.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TRD-01 | Roads in foreign land | Cut everywhere but at home and in unowned land | Cut only in the land of a nation at war with us | high | yes | high | match | built |
| TRD-02 | Foreign cities, Harbors and Airports | Never links | Links unless at war with us | high | yes | medium | match | built |
| TRD-03 | Sea routes | Any water the advances allow | Also explored and outside enemy waters | high | yes | medium | match | built |
| TRD-04 | Blockade | Missing | An enemy combat unit closes its water tile, including barbarian ships and lone foreign Privateers | high | yes | high | match | built |
| TRD-05 | Great Lighthouse and Harbors | No effect | Opens Sea to trade | high | yes | low | match | built |
| TRD-06 | Capitals joined for a deal | One shared map of links, with both nations' advances | Either nation's own network | high | yes | medium | match | built |
| TRD-07 | Cut-off city with its own resource | Keeps it | Keeps it (Civilopedia and paired local resource pass) | high | yes | low | keep ours | closed |

## Later readings

Evidence: [`civ3-rules-audit/later-readings.md`](civ3-rules-audit/later-readings.md)

| ID | Rule | CivCraft | Civ III | Confidence | Checked | Impact | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LAT-01 | Wealth | One gold a shield | One for four shields, for two with Economics, at least one (Civilopedia) | high | yes | high | match | built |
| LAT-02 | Joining a city | Settlers only, also from beside it | Settlers and Workers inside it, while food lasts, up to its size limit (Civilopedia) | high | yes | high | match | built |
| LAT-03 | Satellites | No effect | Reveals the map (Civilopedia) | high | yes | medium | match | built |
| LAT-04 | Advances an era needs | Not Horseback Riding or Feudalism, but Ironclads | The reverse (BIQ) | high | yes | medium | match | built |
| LAT-05 | Barricades and zones of control | No zone | As a Fortress | high | yes | low | match | built |
| LAT-06 | Ships between two land tiles | May pass at the corner | May not | high | yes | medium | match | built |
| LAT-07 | Foreign land at peace | Closed to military units without Right of Passage | Open; a nation may demand that units leave | high | yes | high | match | built |
| LAT-08 | Units expelled | At every peace, military only, to their nearest city | On an accepted demand, all in sight, to the best free tile | high | yes | medium | match | built |
| LAT-09 | Captured units | Any nation keeps them | Destroyed unless the captor could build the type | high | yes | medium | match | built |
| LAT-10 | Hidden nationality | Attacks need a war | Attacks cause none, but not on a city at peace | high | yes | medium | match | built |
| LAT-11 | Disbanding for shields | Also beside the city | Inside it | high | yes | low | match | built |
| LAT-12 | Territory maps | Any time | Need Navigation, as World maps do | high | yes | low | match | built |
| LAT-13 | A person's units regain moves | Before the computers move | After them | high | yes | medium | match | built |
| LAT-14 | Apollo Program | One opens spaceships to the world | Each nation needs its own (Civilopedia) | high | yes | high | match | built |
| LAT-15 | Computer UN holder | Always calls a vote | Only if it and its Gracious friends exceed half | high | yes | high | match | built |
| LAT-16 | Computer UN votes | Also for a Cautious relation | Only for a Polite or Gracious one | high | yes | high | match | built |
| LAT-17 | Computer colonies | None | On strategic, later on any, resources | high | yes | medium | match | built |
| LAT-18 | Computer Radar Towers, Fortresses, Barricades | None | Towers on their best tiles; Fortresses where a defender holds a pass | high | yes | medium | match | built |
| LAT-19 | What a computer city builds | Freeciv's wants | Cheapest fighter shortcut or scored contest in stock record order | high | yes | high | match | built |
| LAT-20 | Launching the spaceship | A launch order | The program wins with ten parts; the Civilopedia launches | medium | yes | low | keep ours | closed |
| LAT-21 | Defenders a computer city keeps | Only enough for the danger in sight | As many as it wants, strongest first | high | yes | high | match | built |
| LAT-22 | Upgrades in a threatened computer city | Only above our own reserve | Defenders, then attackers, with no gold held back | high | yes | high | match | built |
| LAT-23 | When a computer upgrades units | Garrisons and civilians above our own reserve | Fighters and ships freely, the rest with gold to spare | high | yes | high | match | built |
| LAT-24 | What computer nations research | Wants toward a goal, switching when worth it | The best score among advances open now, kept until learned | high | yes | high | match | built |
| LAT-25 | Tax and science rates of computer nations | Freeciv's tax choice, raised for reserves and wanted purchases; buildings sold when broke | A science floor by number of enemies, 32 gold a city in reserve, luxury for war weariness only; no voluntary sales, but a costly unit may be disbanded at peace | high | yes | high | match | built |
| LAT-26 | Where computer nations settle | Freeciv's want, discounted by travel, less for shared tiles, against terrain work | A score of the 21 tiles, best five tiles from a city; the best site close by, then a ship, then the nearest on the landmass; spare Settlers join a city or disband | high | yes | high | match | built |
| LAT-27 | Escorts for Settlers, and Settlers in danger | Freeciv's bodyguards on request; no site within three tiles of an enemy | One escort a Settler, taken within four turns; any foreign fighter within four tiles, at peace too, stops or turns back a Settler without a ready escort | high | yes | high | match | built |
| LAT-28 | Escorts for Leaders, Armies and artillery | Freeciv's bodyguards on request, one a unit; Leaders and guns travelled alone | One to three by cost; Leaders and guns travel only beside a ready escort and flee when alone; escorts take empty cities and pillage | high | yes | high | match | built |
| LAT-29 | How computer attackers and Armies move | Freeciv's invasion, hunter, counterattack and guard plans; Armies defended when no one else could | One target city a landmass by a score of forces, resources, wonders and garrison; attacks by reckoned odds; attackers wait for each other, Armies fill up and go attackers wait for each other, Armies fill up and go alone | high | yes | high | match | built |
| LAT-30 | Computer ships, transports and landings | Freeciv's ferries: ships fetched units, musters before a war, landings at a capture chance of half, reinforcement runs; warships hunted by threat and cost | Units walk to ships in port; transports land everybody at the best site, or beside the weakest enemy city of the cheapest landmass; empty ones wait one to a landmass; ships have escorts; warships attack, bombard, hold straits and blockade in a fixed order | high | yes | high | match | built |
| LAT-31 | Outdated units of computer nations | Kept until lost or upgraded | At peace, attackers and warships far behind what can be built are disbanded down to a quarter of the cities plus one | high | yes | medium | match | built |
| LAT-32 | Escorts of computer attackers | Freeciv's bodyguards | A defender with nothing else to do joins an attacker no faster than it; an attacker waits only for hurt escorts beside it | high | yes | medium | match | built |
| LAT-33 | Raiders of computer nations | None | One attacker or two defenders a landmass go for the enemy's resources and fight only what they cannot lose to | high | yes | medium | match | built |
| LAT-34 | Nuclear targets of computer nations | Largest known city; Freeciv's unit targets | The city worth most by people, output, culture, units and resources; spared if anyone else would be hit; explored or not | high | yes | medium | match | built |
| LAT-35 | Where a computer's Leader goes | A wonder, else an order over ten turns away | The own city cheapest to reach, whatever it builds that he may finish; disbanded with no own city on the landmass | high | yes | medium | match | built |
| LAT-36 | Airdrops | On explored land only; computers reinforced own cities or took empty ones | Anywhere but known water and foreign units; computers drop beside the city marched on and on what the enemy built | high | yes | medium | match | built |
| LAT-37 | Commerce in Anarchy | All luxury | All lost; rates stay. Tax Collectors and Entertainers work; research stops (Civilopedia; the program lets Scientists work) | high | yes | medium | match | built |
| LAT-38 | What computers bombard, and artillery | Our own hit chances; guns approached any target on the map | Shields that can be hurt over their defense, town Walls first, nothing on empty tiles; guns go only within range of the city marched on | high | yes | high | match | built |
| LAT-39 | Cruise Missiles of computer nations | As artillery | Never travel; the dearest defender in range, by experience, if it costs more than the missile | high | yes | low | match | built |
| LAT-40 | Bombers and fighters of computer nations | Bombed first, patrolled on an observed threat, flew recon | Guarded base near a besieged city first, then bomb; one fighter patrols each safe city and the rest spread out; no recon | high | yes | high | match | built |
| LAT-41 | Helicopters, and airlifted defenders | Flew tile by tile, boarded anywhere; computers never used them, and only airlifted attackers | Base-bound aircraft that drop three foot soldiers within six tiles; computers fill and fly them, and airlift defenders to threatened Airport cities | high | yes | medium | match | built |
| LAT-42 | How computers start wars | Plans by our own score, warned of, with a countdown, a muster on land and a limit of wars; Mutual Protection answered a declaration | A row of rolls a turn and the target worth most, doubling the subtotal for a human above twice runner-up power; a secret plan that the first attack on land declares; partners answer an attack on the nation's own land | high | yes | high | match | built |
| LAT-43 | How computers make peace | Our own price, also paid to the person; always willing to talk | One value of peace; the weaker side pays in Workers, an advance and gold; no talks early in a war unless badly hurt | high | yes | high | match | built |
| LAT-44 | Espionage prices and odds | Our risk prices and chances, a silent failure in five, buildings in the price of propaganda | Civ III's prices and chances; some successes traced | high | yes | medium | match | built |
| LAT-45 | What computer Workers do | Freeciv's valuation of every tile | The original's order of jobs and tile choice; two to a tile; no planting | high | yes | high | match | built |
| LAT-46 | Computer defenders beyond the wanted garrison | Freeciv's garrisons, counterattacks and reinforcements | They sally at even odds within eight tiles and fill short cities in peace | high | yes | high | match | built |
| LAT-47 | Air threat behind air defence | AirBombard aircraft in reach of this city | Each detectable hostile bombarding aircraft in reach of any own city once | high | yes | high | match | built |
| LAT-48 | What cleared jungle leaves | Marsh | Grassland (Civilopedia) | high | yes | high | match | built |
| LAT-49 | A resource on cleared land | Lost unless the new terrain could hold it | It stays | high | yes | high | match | built |
| LAT-50 | Where Workers plant and clear | Planting on forest, no technology, any land | Grassland or plains, Engineering, own or unowned land, never a city | high | yes | high | match | built |
| LAT-51 | Founding on forest or jungle | Trees stay | Ground beneath, no shields | high | yes | medium | match | built |
| LAT-52 | Founding and pillaging on another's land at peace | Refused; pillage free | Asks, then war | high | yes | medium | match | built |
| LAT-53 | Ships attacking land units | All but the Submarine | Never | high | yes | medium | match | built |
| LAT-54 | Irrigation water | Any adjacent water or river | Fresh water, irrigation or a watered city | high | yes | high | match | built |
| LAT-55 | Forts and colonies on Marsh, Volcano; Fortress on rivers | Allowed; refused | Refused; allowed | high | yes | high | match | built |
| LAT-56 | Offshore Platform on Ocean | Needs an Oil Platform | Every water tile | high | yes | high | match | built |
| LAT-57 | Fort, Farmland, Oil Well, Oil Platform | Exist | No such jobs | high | yes | high | match | built |

## Implementation checks

The eight researched rows were implemented in the Conquests review
worktree. The first comparison column preserves the behavior being replaced.
No changes to custom espionage or vassal rules were requested.

| Rule | Evidence and regression checks |
| --- | --- |
| `DIP-13` | [Embargo partners](civ3-rules-audit/diplomacy.md#embargo-partners-dip-13). A paid clause binds both parties. Ending one of two partnerships leaves the other in force. |
| `UNT-11` | [Upgrade all](civ3-rules-audit/routine-review.md#upgrade-all). Shift-U checks the entire bill, revalidates changed eligibility and keeps selected IDs. Test exact funds, one gold short, an ineligible unit and cancellation. |
| `AI-04` | [Concurrent orders](civ3-rules-audit/coverage-review.md#wonders-workers-and-ships). Own current orders and worklists block another AI selection. A rival's order does not. |
| `AI-05` | [SDI](civ3-rules-audit/coverage-review.md#spare-defenders-and-aircraft) and [tactical demand](civ3-rules-audit/routine-review.md#tactical-weapons). Count other humans' live and current orders by range. Exclude future queues and self. |
| `AI-06` | [Defender sequence](civ3-rules-audit/coverage-review.md#defender-sequence-and-map-queries). Compare three turns with four, own against hostile, civilian against ground defender. |
| `AI-07` | [Exploration](civ3-rules-audit/routine-review.md#exploration). Shared quotas and planned war affect exploration before retreat. [Exhaustion persists](civ3-rules-audit/routine-review.md#exploration-reset-timing) across turns and reloads. Newly safe water permits another search. |
| `AI-08` | [Warships](civ3-rules-audit/routine-review.md#warships). Test 12 cities at peace and war and assign a transport escort. |
| `AI-09` | [Financial veto](civ3-rules-audit/routine-review.md#financial-veto). Test support at and beyond the allowance, stored research and the minimum time boundary. |

## Three follow-up passes

The [paired readings](civ3-rules-audit/three-passes.md) add COM-64 through
COM-66 and refine GOV-11, WRK-04 and LAT-42. The audit now has 354 rows,
319 built and 35 closed. The Checked column has 351 yes and 3 BIQ after the
[production review](civ3-rules-audit/production-and-academy.md#lat-19-production).
No partial checks remain in the table.
Built describes the listed decision, including the provisional COM-17.

## Next areas

The [movement, refusal and synchronization review](civ3-rules-audit/movement-refusals-and-sync.md)
adds stack visibility, threat and terrain checks, reputation responses
and Turnless readiness, lag, pause and recovery tests.

The [route, price and timer review](civ3-rules-audit/routes-prices-and-timers.md)
updates AI-07, LAT-19, DIP-06 through DIP-12, COM-55 and LAT-42. It covers
search order, the player negotiation table,
and the split between Turnless city production and national accounting.
The source rows and historical inventory counts stay unchanged.

The [target, counteroffer and turn review](civ3-rules-audit/targets-counters-and-turns.md)
refines AI-07, LAT-19, DIP-06, COM-55 and LAT-42 with paired readings,
implementation boundaries and regression cases.

The [previous paired readings](civ3-rules-audit/power-and-renewal.md)
update LAT-42 power, UNT-11 cargo, DIP-06 ongoing deals and the AI-07
and LAT-19 Explore state. These refine existing rows. See also
the [six paired investigations](civ3-rules-audit/follow-up.md)
that supersede the [implementation audit](civ3-rules-audit/final-audit.md).
They also correct MAP-03 first-city units, LAT-38 bombardment, LAT-19
role counts, installation work, ECO-57 propaganda, ECO-39 forced sales,
DIP-06 breach order, TRD-04 blockades and VIL-05 mercenaries.
The follow-up fixes VIC-02 resister scoring, WON-04 tourism boundaries,
LAT-36 work-area doubling and ENV-03 disorder timing. The table above records the original scope of each
change. Its CivCraft column often describes behavior before implementation.

| Follow-up | Evidence and next check |
| --- | --- |
| Military Academy | [COM-17](civ3-rules-audit/production-and-academy.md#com-17-military-academy). Revisit only with evidence of a different effect or a number for the Civilopedia benefit. |
| Production | [LAT-19 limits](civ3-rules-audit/production-and-academy.md#limits-of-the-check). Check scenario visibility overrides and remembered camps on Explore routes. Replay of role changes on upgrade and multiple plant sales remains unverified. |
| Diplomacy and AI | [Strategy and diplomacy](civ3-rules-audit/three-passes.md#strategy-and-diplomacy). Check proactive offers, nonstock technology flavors, simultaneous failures across multiple packages, protector exemptions and movement outside the declaration scan. Check empty occupier visibility for airdrops. |
| Turn and terrain checks | [Economy, units and map](civ3-rules-audit/three-passes.md#economy-units-and-map). Trace first worker dispatch, original slot reuse after upgrades, interrupted rounds, peer loopback and load timing, Anarchy UI, trade flags, structure cleanup and insolvency selection. |
| Remaining research | [Early batches](civ3-rules-audit/archive-01-29.md), [later batches](civ3-rules-audit/archive-30-42.md) and [entry points](civ3-rules-audit/exe-inventory.md#additional-entry-points) track other branches. Keep unconfirmed branches undetermined until stronger evidence resolves them. |
