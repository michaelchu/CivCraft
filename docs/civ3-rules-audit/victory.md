# Victory, standing and remaining values

Both readings cover normal Conquests rules. Paths start at
`crates/civcraft-sim/src/sim`.

## World shares and endings

The program counts land and Coast at 0x4fae21, then population at
0x4faede. It uses strict comparisons with two 66 percent defaults at
0x4fb63f–687. Civilopedia 975–979 instead requires 70 percent of both,
which takes precedence. `politics/score.rs` uses that boundary and includes
Coast for both domination and UN shares. UN candidates include the holder
and those with at least 25 percent of either share, at most three, following
Civilopedia 1002–14 over 0x4fb961 (strictly over a quarter). If only one,
add the largest other nation by population. The countdown at 0x4fbaa2
skips ten intervening turns. 0x4fc0b3 requires three votes among five
including abstainers. See `politics/united_nations.rs`.

Conquest checks for one survivor (0x4fb077). Civilopedia 965–72 requires
launch after Apollo and ten components. 0x4fb17e checks the required part
counts but the launch interaction is unclear. 0x4fb6bd and 0x4fb8c6 check
20,000 city culture or the national target and twice the nearest rival,
consistent with Civilopedia 987–1000 and `urban/culture.rs` for stock sizes.
Scenario overrides, simultaneous endings and multiplayer remain open.

## Score

At 0x542974–aa2 population minus unhappy and resisting citizens plus
happy citizens is added to land, Coast and future advances, then multiplied
by the difficulty index plus one. Six people including two happy, one
unhappy and one resisting, ten land, two Coast and one advance give 57
on Regent. The simulation uses its own mood calculation, which does not
yet expose a distinct rebel count. Specialists count once.

The running average at 0x542b27 and comparison at 0x4fc5a4 rank 58.5
above 58 even when both display 58. Civilopedia 1016–23 confirms equal
weighting. We retain integer totals and divide at comparison, avoiding
per-turn float rounding. The 540-turn limit agrees with 0x542788.
0x4fa0e7 suggests an early-win bonus equal to remaining calendar years
times difficulty plus one. Which endings qualify remains uncertain.
Historical title thresholds were not found.

## Content, specialists and plague

Civilopedia 134–147 and DIFF give 4, 3, 2, 2, 1, 1, 1, 1 content
laborers by difficulty before modifiers. 0x4c51ac uses the owner's
difficulty, normally Regent for computers (0x574201). On Emperor five
laborers start with one content and four unhappy. `finance/economy/city_mood.rs`
agrees. CTZN and 0x4b79b7–7a29 match `finance/economy.rs` and the effect
table. Two scientists, a tax collector and an entertainer give six
research, two gold and one happy face. See Civilopedia 2021–38.

Plague is gated by a scenario flag at 0x4fe5db. The city check at
0x4bac00 uses size, commerce and connectivity. The technology operand
at 0x4bacbc appears to be index eight (Writing) while Civilopedia 428–435
and 6525 name Sanitation. The standard BIQ does not establish an enabled
calendar or severity, so no outbreak is introduced.
