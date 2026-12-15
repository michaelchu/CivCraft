# Sonata tuning results

**Keep Classic as the default and leave Sonata's built-in settings intact.**
This study covered the original 40 settings. The [profile guide](SONATA_PROFILES.md)
also describes five newer [planning settings](SONATA_PROFILES.md#test-the-planning-changes).
Each setting can change for one seat without rebuilding.

- **Expansion.** Built-in Sonata led the matched Classic seat on score
  on 18 of 24 [fresh starts](#fresh-maps-after-200-turns) at 200 turns.
  The combined opening change cleared all four original warnings on
  three known starts but reduced score on 19 fresh starts.
- **Victory.** In [12 matched starts through game over](#playing-12-fresh-starts-to-victory),
  built-in Sonata won twice, Classic once and `growth-first` once.
  The wins came from only two starting positions. This sample cannot
  establish which controller is stronger overall.
- **Research.** Sonata produced 26.8% less science in total than Classic.
  On [one map](#a-selected-technology-can-stand-still) it spent 89 turns
  on a selected technology without producing any science. In a later
  [three-turn replay](#wealth-and-research-on-turn-319), an optional
  change restored 72 science at a cost of 77 gold relative to the control.
- **Defence.** In three earlier collapses, 69 of 70 lost cities had fewer
  defenders in place than requested at the [last warning](#did-the-garrison-arrive).
  Test arrival times before assigning more units.

This follows the [implementation report](SONATA_REPORT_2026-12-14.md)
and the [experiment design](SONATA_REVIEW_AND_TUNING.md#proposed-experiment-workflow).
See [replays and runtime](#replays-and-runtime) for the save-format change
and [reproduction commands](#reproducing-the-tests) for the experiments.

## How to read the results

The full-game comparisons predate the Genesis default and the revised Tiny map size.
Use the pre-merge revision (`1ea1296f`) to reproduce the original maps from
seeds. For a decision on a particular turn, replay the saved campaign.

The seven comparison panels contain 549 game records across 41 distinct
starts. Of these games, 531 ran for 200 turns and 18 ran for 250. Comparing
each policy with the relevant baseline and, where available, Classic yielded
657 paired comparisons. Several panels reuse the same maps. The staged
scenarios, reproduction checks, checkpoint experiments and games through
victory are separate.

Every comparison changes one seat on an identical generated Tiny map. The
other three seats use Classic. Unless specified, the endpoint is 200 simulated
turns or game over, whichever comes first. A score lead at that point is
provisional. Higher, tied and lower count individual starts. Each total change
is the sum of paired differences. City growth is pooled across qualifying
cities when they have been held for 60 turns.

The 12 tuning seeds and the other published starts are development data.
Their outcomes were known before selecting profiles. The fresh comparison
uses seeds 73001 through 73024, cycling seats 0–3 and continents, pangaea and
archipelago. Each seat and landform combination occurs twice. The primary
opening experiment combines two changes that addressed different failures.
Single-change arms isolate each contribution. The other arms test garrisons,
research and diplomacy. Each has an all-Classic control in the same seat.

Look first for repeatable score improvement, then check for new failed checks,
eliminations, lost cities, lost technologies and longer research stalls. A
high total driven by one outlier is weak evidence. Even a consistent short-run
lead would need confirmation through complete games before a default change.

## Baseline and regression checks

Each of the 40 settings was changed alone in a two-Sonata-seat game. The
report showed just the requested setting and the new policy name for the
selected seat. Its other settings, the second seat and both seats' budgets
matched the baseline. Each setting survived a reload after the file was
replaced with invalid TOML. Supplying the invalid file directly failed
before play in all 40 cases. These tests cover configuration and persistence.
A setting still needs a relevant game situation to change a decision.

All 119 registered scenarios passed at seed 42, with 377 individual
checks. Reporting winners uncovered a stale result in `combat-matrix`.
The fixture cleared the end-of-game message after setup but kept the
temporary winner. Clearing both left all 119 event streams, snapshots and
grades unchanged. The 36 Sonata scenarios also passed on seeds 42, 7 and
99 with each of the built-in, `defer-wonders` and `growth-first` policies.
These sets overlap.

The Rust workspace passed 2,530 tests. Seven were ignored by default. The
long government stability test passed separately in release mode. The
remaining six were manual map diagnostics and rendering timing probes.
Formatting, workspace and headless Clippy, the separate documentation test
command and seven comparison runner tests passed. The documentation test
command found no examples to execute. This was a headless evaluation.
Visual review was skipped because `CIVCRAFT_SOURCE_DIR` was unset.

The 24 published games reproduced their earlier snapshots and grades exactly.
After removing the two new trace annotations for build eligibility and siege
unit IDs, every retained event stream also matched. The totals were 8,327
points and 326 cities held. Four original checks still failed on three
starts. No checks were relaxed to obtain these results.

The first 72-game study was also repeated after adding the remaining
settings and traces. All 72 snapshot streams matched, as did all retained
event streams after normalizing the expansion, launch, rate and garrison
trace details. The repeated games do not add independent evidence.

## Fresh maps after 200 turns

Among the 216 games, no alternative
showed a consistent advantage across the 24 new starts. Built-in Sonata
beat the same Classic seat on score in 18 games and trailed in six.
Its median advantage was 53.5 points. It had fewer technologies on
17 starts, tied on two and led on five. All 216 tested seats survived
through turn 200.

| Controller in the test seat | Score | Techs | Cities held | Cities lost | Units | Forced upkeep losses | Still in Despotism |
|---|---:|---:|---:|---:|---:|---:|---:|
| Classic | 7,241 | 517 | 259 | 41 | 804 | 13 | 1 |
| Built-in Sonata | 8,041 | 476 | 338 | 22 | 1,406 | 1 | 3 |

Sonata had more units than Classic on 22 of the 24 maps. Even allowing
for its extra cities, it had 4.16 units per city to Classic's 3.10.
These counts include Workers and Settlers. Sonata finished in Monarchy
on 21 maps. Classic finished in Republic on 16. Unit support and
government choice both matter to the cost comparison.

The next table compares each adjustment with built-in Sonata. Positive
loss changes mean more cities lost. The last column counts individual
failed checks added and cleared. The baseline failed six checks, four
for expansion and two for growth.

| Policy | Higher / tied / lower | Median score change | Total score change | Tech change | Loss change | Added / cleared |
|---|---:|---:|---:|---:|---:|---:|
| `growth-first` | 5 / 0 / 19 | −25.5 | −697 | −9 | −5 | 5 / 5 |
| `defer-wonders` | 0 / 23 / 1 | 0 | −1 | −3 | 0 | 0 / 0 |
| `early-growth` | 5 / 0 / 19 | −25.5 | −713 | −9 | −5 | 5 / 4 |
| `calm-garrison` | 12 / 1 / 11 | +1 | −130 | −10 | +2 | 4 / 2 |
| `science-50` | 7 / 4 / 13 | −1 | +2 | +7 | +6 | 1 / 0 |
| `diplomatic` | 2 / 18 / 4 | 0 | −26 | −4 | +2 | 0 / 0 |
| `defensive` | 6 / 15 / 3 | 0 | +9 | −9 | −4 | 0 / 0 |

**The opening experiment.** The combined `growth-first` change lowered
mean score by 29.0 points. A percentile interval from 20,000 paired
resamples of the 24 starts ran from −48.3 to −9.1 at 95%. The two-sided
sign test gave p = 0.0066. Removing the single worst start still left a
580-point deficit. These checks apply to the primary comparison alone.
On continents the total fell by 295 and on pangaea by 399. On archipelago
it fell by three. There were only eight starts of each type.

Moving the limit on population spending from four cities to two explains
most of the change. Adding wonder deferral to that adjustment changed the
score only on 73006, up 16. With the population adjustment alone, every
second founding date was unchanged. The third came later on 16 maps, at
the same time on four and earlier on four. The median delay was nine turns.
The fourth came 13.5 turns later at the median. The combined policy raised
average size at age 60 from 3.73 to 4.04 but reduced qualifying cities
from 168 to 142. It founded 317 cities to the baseline's 358.

**Smaller garrisons.** Lowering the quiet-city target cut the number
of units by 303 but also cut cities held by 48. By turn 100 the games
had produced 20 fewer Spearmen and 79 more completions of Wealth. By
turn 200 they had completed 54 fewer Settlers and 48 fewer Workers.
The median treasury difference was −20.5 gold at 150 turns and +2.5
at 200. Reducing the standing force did not reliably fund more research
or settle more land.

**How much research came through?** All 216 games were replayed after
adding science accounting. Each retained event stream and snapshot
matched byte for byte, and the earlier grades and non-timing statistics
were unchanged. No tested seat recorded a missing research target. Built-in
Sonata still produced 26.8% less science in total than Classic. It
produced less on 19 maps, including 13 where it led Classic on score.
There were 4,800 observed turns for each Sonata policy and 4,789 for
Classic. On ten starts Classic founded its first city one or two turns
later. The longest run is the worst single case for each policy.

| Policy | Total science | Turns at zero | Share at zero | Longest run at zero | Techs |
|---|---:|---:|---:|---:|---:|
| Classic | 72,970 | 173 | 3.6% | 16 | 517 |
| Built-in Sonata | 53,421 | 529 | 11.0% | 41 | 476 |
| `growth-first` | 53,947 | 421 | 8.8% | 17 | 467 |
| `defer-wonders` | 52,668 | 529 | 11.0% | 41 | 473 |
| `early-growth` | 53,946 | 419 | 8.7% | 17 | 467 |
| `calm-garrison` | 56,922 | 547 | 11.4% | 28 | 466 |
| `science-50` | 57,233 | 557 | 11.6% | 44 | 483 |
| `diplomatic` | 53,668 | 501 | 10.4% | 41 | 472 |
| `defensive` | 52,059 | 575 | 12.0% | 26 | 467 |

Raising the science floor improved output on 18 starts, with a median
gain of 91.5. Yet the policy had more zero-output turns on 13 maps and
lost six additional cities overall. On 73007, the longest stretch grew
from 41 to 44 turns. The rate rule can set the floor aside when the
treasury cannot cover the projected deficit. Increasing the floor also
lowers the tax cap used to approve new expenses. Test the affordability
and recovery decisions directly before increasing that setting again.

With smaller garrisons, the total gain of 3,501 science came from
increases on only eleven maps. The median change was −49. Count
technologies separately. Their costs vary, acquisition can come from
other sources and a partially researched technology does not count.

**Defence and campaigns.** The stronger warned-front policy saved four
cities in aggregate at the cost of nine technologies and 11 fewer
launches. Built-in Sonata launched 20 formal campaigns across seven
starts. Thirteen withdrew, with six citing losses, five citing poor
odds and two lacking a unit that could take the city. Seven were still
open and none had captured its target. Two cities transferred to the
test seat outside those recorded successes. Check the unresolved plans
before drawing conclusions about the value of a launch.

## Playing 12 fresh starts to victory

Seeds 73013–73024 cover each seat and landform combination once. The
test seat used Classic, built-in Sonata or `growth-first`. All three
opponents remained Classic. A win belongs to the seat the game declared
the winner. A leader at 200 had no opponent with a higher score. The
limit was 540 simulated turns. These 36 games are separate from the
nine runs on [earlier maps](#four-earlier-maps-through-victory).

| Controller | Led at 200 | Won from a lead | All wins | Survived | Cities lost | Forced upkeep losses |
|---|---:|---:|---:|---:|---:|---:|
| Classic | 3 | 1 | 1 | 11 | 136 | 31 |
| Built-in Sonata | 2 | 1 | 2 | 10 | 109 | 1 |
| `growth-first` | 2 | 0 | 1 | 8 | 99 | 0 |

Built-in Sonata outscored the matched Classic seat on nine of these
12 starts at turn 200. A better result than the same seat in another
game still leaves three rivals to beat. Only two of the seven leaders
across the three groups won their games.

- **73018, Netherlands.** Classic led at 200 with 508 points but lost
  to Greece. Built-in Sonata was third at 370 and won on score with
  1,286 at 540. The combined profile was second at 409 and won by
  culture at 472.
- **73024, America.** Built-in Sonata won by culture after 503 turns
  despite trailing Zululand 964 to 1,097 on score. Classic won its
  game on score at 540. The combined profile lost to Rome.
- **73017, Rome.** The combined profile trailed built-in Sonata
  332 to 380 at turn 200. It survived with 15 cities. The baseline
  lost 23 cities and was eliminated. Neither won.
- **73020, Carthage.** All three controllers were leading their own
  games at turn 200. None won. The combined profile had the highest
  interim score of the three, 436. It was eliminated after losing
  23 cities. Every behaviour check passed.

Both Sonata profiles won on 73018 and neither won on ten of the
twelve starts. Treat the differences as cases to examine. With only one
different win between these profiles, a change in default would rest
on a single map. Lower city losses also need context. A seat with fewer
cities, or one eliminated early, can spend less time exposed to losses.

### Does the early technology gap persist?

On these 12 starts built-in Sonata trailed Classic by 19 technologies
in total at 200 turns. It finished 82 ahead at the endpoints, but the
games lasted different lengths. To compare at equal times, take the
nine starts on which both seats were still alive at 400 turns.

On those same nine maps, Sonata went from 16 technologies behind at
200 turns to 26 ahead at 400. Its relative position improved on six
maps and worsened on three. On 73021 it went from two behind to 19
ahead, while on 73017 it went from one ahead to 14 behind. Only four
pairs reached 540 with both seats alive. The early research shortfall
is real, but the survivors do not all follow the same trajectory.

### What the behaviour checks missed

Four of the six eliminated Sonata seats in the fresh full games passed
every behaviour check. Of 208 city losses, 204 had a recent warning
and were marked defended. In 190 of those cases the last warning
showed fewer defenders present than requested. In 87, assigned units
elsewhere could have covered the shortfall. In 26, no defender stood
in the city. These counts overlap and use the [same method](#did-the-garrison-arrive)
as the earlier cases below.

| Policy | Launches | Captured target | Withdrew | Destroyed | Still open |
|---|---:|---:|---:|---:|---:|
| Built-in Sonata | 110 | 10 | 99 | 0 | 1 |
| `growth-first` | 94 | 8 | 81 | 3 | 2 |

The baseline cited losses in 73 withdrawals and poor odds in 18.
Of the seven unresolved baseline launches on the 24 fresh maps at
200 turns, four were on maps selected for full games. Three withdrew.
On 73020, plan 95 captured its target on turn 225. The same seat
eventually lost 27 cities. An individual capture can coexist with a
collapsing front.

### Verification through game over

Across all 45 complete games, 29 reached the 540-turn limit and ended
on score. Eleven ended by conquest, four by culture and one by space
victory. They ran for 22,610 simulated turns in total. Each recorded
opening matched its corresponding 200-turn run, covering 198,520
retained events after allowing for the two added trace details.

These games began before the report included a structured result.
Reopening each terminal save produced the same end message, seat
state and final turn with zero turns advanced. The reported winner
and victory condition came from that saved result. An independent
comparison run on 73024 reproduced all three event streams, starting
and ending snapshots, winners and victory conditions. The per-turn
science check below used a separate repeat of 73014.

## First 12 starts

The baseline totaled 4,392 points, 230 technologies, 165 cities held and 9
cities lost. Every baseline check passed. Positive loss changes mean more
cities lost. A new failure counts once per check per start.

| Profile | Higher / tied / lower | Median score change | Total score change | Tech change | Loss change | New failures |
|---|---:|---:|---:|---:|---:|---:|
| `science-30` | 5 / 0 / 7 | −11 | −99 | −8 | +3 | 0 |
| `science-50` | 3 / 1 / 8 | −7 | −80 | −1 | +3 | 2 |
| `calm-garrison` | 9 / 0 / 3 | +13.5 | +124 | −1 | 0 | 4 |
| `siege-cost` | 1 / 10 / 1 | 0 | −1 | 0 | 0 | 0 |
| `siege-off` | 2 / 10 / 0 | 0 | +44 | −3 | 0 | 0 |
| `defer-wonders` | 0 / 12 / 0 | 0 | 0 | 0 | 0 | 0 |
| `early-growth` | 2 / 0 / 10 | −30 | −497 | −4 | +6 | 4 |
| `early-withdrawal` | 1 / 11 / 0 | 0 | +5 | 0 | 0 | 0 |
| `revolution-fund` | 0 / 8 / 4 | 0 | −20 | −9 | 0 | 1 |
| `lean-front` | 4 / 3 / 5 | 0 | +75 | −5 | +1 | 0 |
| `bolder-launch` | 4 / 6 / 2 | 0 | −26 | −3 | 0 | 0 |
| `diplomatic` | 2 / 7 / 3 | 0 | −34 | −2 | +3 | 1 |
| `defensive` | 1 / 3 / 8 | −13 | −139 | −3 | 0 | 1 |

**Expansion.** Deferring wonders left retained non-agent events unchanged
on these 12 starts. Protecting population at two cities raised pooled
age-60 size from 3.57 to 3.96, but reduced cities founded from 168 to
143. In every pair the first Settler and second city arrived on the same
turns. In every pair the third founding was later with `early-growth`.
The delay ranged from two to 25 turns, with a median of 14. This setting
affects both how much population the city keeps and when young cities
start resting after a population payment.

**Army size.** Reducing the minimum in quiet, exposed cities changed the
composition more than the total. Spearmen fell from 408 to 375, but all units
fell only from 789 to 784. Both policies finished with 4.78 units per city.
Four seats stayed in Despotism, down from six. The score changes ranged from
−53 to +54. Three starts failed the growth comparison (42, 7, 3) and one also
stalled expansion (7).

Through the first 100 turns, these games collectively produced 15 fewer
Spearmen, 12 more Workers and five more Settlers. By turn 200 Carthage alone
held 24 additional Numidian Mercenaries. The median paired treasury change
went from −7 gold at 100 turns to +25.5 at 200. Four of the twelve seats
ended with less gold. Count equivalent unit types when reviewing one
civilization's spending.

**Fronts.** The larger warned-front target in `defensive` changed garrison
requests on 780 turns. Losses were unchanged in total. Launches fell from
24 to 15 and target captures fell from six to three. The lighter
`lean-front` also kept six captures and had three seats in Despotism.
Seed 42 alone added 88 points. Without it, the other eleven lost 13 in
total. Both the median and the number of starts that improved matter here.

**Money and research.** The 30% science floor changed the chosen rate
on 445 turns and the 50% floor on 417, each compared with the baseline
rate rule applied to that policy's own ledger. Neither reduced the number
of seats in Despotism.
The science floor also determines the build tax ceiling. Raising it can
restrict recurring costs while reducing gold available for a revolution.
Of 40 recorded baseline valuations in Despotism where Sonata wanted a
revolution, 37 showed a treasury below the bill. These came from nine
starts. The median shortfall was 102 gold. Only nine of the 37 had a city
threat report on that turn. A seat can contribute several observations.

For example on seed 42 at turn 163 the AI wanted Monarchy. It had 156
gold against an estimated bill of 367. The forecast charged 46 per turn
in unit upkeep under anarchy before crediting taxmen. The rate decision
later that turn recorded just 14 in current unit upkeep and eight for
buildings. By turn 199 the bill had grown to 431 against 145 in hand.
Three cities then had incoming threats. A cut to the fixed 20-gold
margin alone would have left both shortfalls largely intact.

Allowing up to 20 extra tax points for a planned change of government
affected the chosen rate on 134 turns. Monarchy was adopted on seeds 31
and 64 where the baseline stayed in Despotism. Seed 7 was still in
anarchy at the cutoff. Overall, seven seats had completed an adoption,
up from six. The nine-technology cost and the new growth failure on
seed 7 argue against applying the exception to all seats.

**Deals and campaigns.** Halving the minimum offer value raised proposals
from 49 to 61 and acceptance reports from 26 to 30. It also left two
fewer technologies and three more city losses in total. Reducing the
launch margin from 1.30 to 1.15 produced just two launches below the old
threshold. Target captures fell from six to five. The earlier withdrawal
threshold changed non-agent events on only one of the twelve maps.

**Siege.** Halving the assumed shield cost changed retained non-agent events
in five starts. Their median first difference was on game turn 191.
Disabling only siege imagining changed such events in three starts. Both
experiments finished with six captures, the same as baseline. The early
endpoint gives little reason to remove siege imagining.

## Known failures

The combined `growth-first` policy passed all 108 staged Sonata runs and
cleared all four failures in these three games. The original score total
of 693 rose to 949. These are the cases that motivated the two settings.

- On **seed 9**, the only city was building the Pyramids. Four consecutive
  expansion reviews counted it as eligible even though the AI protects
  wonders from switching. With `defer-wonders` the first Settler finished
  on game turn 47 instead of 81. All four stalls cleared, final cities rose
  from 6 to 13, and score rose from 213 to 235.
- On **seed 10**, `early-growth` began protecting population at two cities
  instead of four. Average qualifying size rose from 2.67 to 3.67, cities
  held rose from 4 to 7, and score rose from 243 to 322. Both campaigns
  withdrew. This also cleared the original piecemeal destruction warning,
  though the change reshaped the game well before the fighting.
- The more direct **seed 10** test, `early-withdrawal`, kept the same
  three-unit launch on turn 124. Losing one unit on 129 triggered a withdrawal
  with two survivors. Under the baseline both were lost on 131. This cleared
  the campaign warning, but the growth warning remained and score fell to 230.
  Repeating just 20 turns from a shared save after 120 turns reproduced the
  two outcomes for plan 36. A third threshold of 0.40 gave the same outcome
  as the default 0.50. Losing one third exceeded 0.30 alone. All three
  policies had 204 points at the end of that window. The earlier withdrawal
  left three cities to the baseline's four.
- On **seed 16**, two flagged reviews covered just three turns. In each case,
  cities qualified by population but the policy protected their current builds.
  None were building wonders. War followed on turn 98 and Sonata still founded
  14 cities. The checker still flags this case and the 32 flagged turns
  on seed 9. With `early-growth`, seed 16 finished with 21 cities, up from
  13, and its score rose from 237 to 371. Neither review stalled.

## When should a city keep more citizens?

The third founding delay prompted a follow-up on the 12 tuning starts
and the three known failures. The empire size threshold controls when
Settlers must leave at least two citizens and when recently depleted
cities receive protection. The rest period controls how long that
protection lasts. All other settings, including wonders, stayed at
baseline. The six combinations ran on all 15 starts. The 30 repeated
games reproduced the earlier snapshots and retained events after removing
the added siege unit IDs.

The first four result columns are for the 12 tuning starts. The last
two are for seeds 9, 10 and 16. Score changes are totals against the
four-city, 20-turn default. The delay is the median change in the third
founding date. Flags count all failed checks in that group.

| Cities | Rest | Higher / tied / lower | Score change | Delay | Flags | Failure set score change | Failure set flags |
|---:|---:|---|---:|---:|---:|---:|---:|
| 4 | 20 | 0 / 12 / 0 | 0 | 0 | 0 | 0 | 4 |
| 3 | 20 | 2 / 3 / 7 | −199 | 0 | 0 | +107 | 1 |
| 2 | 20 | 2 / 0 / 10 | −497 | +14 | 4 | +232 | 1 |
| 4 | 10 | 3 / 4 / 5 | +52 | 0 | 0 | +92 | 5 |
| 3 | 10 | 5 / 2 / 5 | +14 | 0 | 1 | +110 | 1 |
| 2 | 10 | 5 / 0 / 7 | −165 | +6 | 3 | +76 | 1 |

Shortening the rest period helped at the two-city threshold but still
left a deficit. The three-city threshold with a 20-turn rest moved the
delay to the fourth founding, a median of 10.5 turns later. With four
cities and a ten-turn rest, seed 7 alone gained 69 points. The other
eleven lost 17 in total. That policy also introduced a growth failure
on seed 16.

For the next opening experiment, separate the minimum population left
after a Settler from eligibility for the rest period. Today the same
threshold changes both. Test the two decisions from shared saves before
the third and fourth settlements, then use new seeds for validation.

## Four earlier maps through victory

These starts were chosen from the earlier assessment for diagnosis.
The 200-turn scores come from the original comparison. Each longer
run reproduced that game's recorded events through the cutoff, allowing
for the added trace details. A cell in the last two columns gives the
tested seat's result and the number of turns until the game ended.

| Seed | Nation | 200-turn score, Sonata / Classic | Built-in Sonata | Classic |
|---|---|---:|---|---|
| 71001 | Romans | 480 / 371 | Won on culture, 517 | Lost on score, 540 |
| 71002 | Iroquois | 445 / 395 | Lost by conquest, 426 | Won by conquest, 306 |
| 71003 | Sumeria | 438 / 308 | Won on culture, 441 | Won on score, 540 |
| 71007 | Ottomans | 369 / 426 | Lost by conquest, 443 | Won on score, 540 |

All four Sonata seats passed every behaviour check through game over.
On archipelago seed 71003, Sonata kept all 22 cities and finished with
66 technologies. Classic won from the same start with 15 cities, six
losses and 62 technologies. The cultural victory needed neither a recorded
fleet departure nor an air strike.

### Two games that went from second place to elimination

On seed 71007, seat 2, the baseline finished second with 369 points.
It lost ten cities from turn 165 through turn 200 despite passing all the
automated checks. At 200 turns `growth-first` was seven points behind but
held 26 cities to nine, had 23 technologies to 19, and had lost no cities.
It also faced a different war. The first declaration against it was on
turn 199, compared with turn 162 for the baseline. A difference in losses
here does not establish that the profile responded better under pressure.

To test the response directly, every policy resumed the same baseline save
after 160 turns with 16 cities. The first two declarations against the seat
were on turns 162 and 164. The baseline's final save matched an uninterrupted
game byte for byte.

| Policy over the last 40 turns | Cities lost | Cities held | Score | Techs | Units |
|---|---:|---:|---:|---:|---:|
| Built-in Sonata | 10 | 9 | 369 | 19 | 46 |
| `defensive` | 10 | 9 | 369 | 20 | 39 |
| `calm-garrison` | 13 | 5 | 340 | 19 | 18 |

`defensive` changed garrison requests on 24 turns without reducing losses.
`lean-front`, `growth-first`, a counterattack odds floor of 0.55 and zero
extra gold retained for Walls each reproduced the baseline's non-agent
events. This case belongs in the regression set for relief timing and
replacement capacity. A high interim score alone missed the collapse.
The built-in seat eventually lost 22 cities and was eliminated. Seat 3 won
by conquest after 443 turns.

Playing `growth-first` from the beginning delayed the collapse. After 220
turns the Ottomans had 28 cities to the Mongols' 13 and 120 units to
their 68. The Ottomans lost their last city on game turn 449. The Mongols
won on score at 540 turns. All 29 losses had been flagged as defended
and all five Ottoman campaigns ended in withdrawal. Every automated
behaviour check passed in this game too. Classic from the same Ottoman
start won at the limit with 1,276 points, 20 cities and 57 technologies.

On **seed 71002**, seat 1 was second with 445 points and 16 cities at
200 turns. Classic from the same start had 395 points. Sonata had faced
declarations from seats 0, 3 and 2 on turns 158, 177 and 199. It lost
its last city on 320 and the Inca won by conquest after 426 turns.
Classic in seat 1 won its own game by conquest after 306 turns.

All 19 of Sonata's lost cities on 71002 were flagged as both seen coming
and defended. The check includes defenders en route and defensive builds
in progress. It measures whether Sonata reacted. It cannot establish that
enough help arrived in time. On both 71002 and 71007 the eliminated seat
passed every full-game behaviour check. The comparison runner reports
new and avoided eliminations separately to catch this.

### Did the garrison arrive?

For each lost city, match the analyzer's warning interval to the last
`city_threat` report. Compare the land military units physically present
with the AI's requested number. The last column counts the shortfalls that
would disappear if every unit assigned from elsewhere had already arrived.
The counts overlap.

| Seed and policy | Losses marked defended | None present | Below requested number | Enough if all assigned units arrived |
|---|---:|---:|---:|---:|
| 71002, built-in | 19 | 2 | 19 | 10 |
| 71007, built-in | 22 | 4 | 22 | 4 |
| 71007, `growth-first` | 29 | 4 | 28 | 16 |

All 70 last reports estimated an enemy one turn away. On 71002, city 53
on turn 174 needed four defenders. Four were assigned elsewhere for that
city, zero stood in it, and it was lost on 175. On 71007, city 21 on
165 needed seven, with only two present and two assigned from elsewhere.
These examples suggest two different problems. Test whether the AI can get
help there in time, and whether enough units are available to send at all.

These are losses selected after the fact. They cannot establish how often
shortfalls lead to losses. The reports describe a decision point and can
precede the battle. They also count units without adjusting for quality.
The runner keeps the original check and reports these counts separately.

**Emergency defenders.** The implementation report suggested adding
population rushing for young cities under Despotism. The existing
[response rule](../crates/civcraft-agents/src/sonata/defense.rs) already
allows this at size two if a city is empty or a threat is within one turn.
Across the original 36 games, 65 defender rushes succeeded under Despotism,
including 43 at size two or three. In 12 cases the city was lost within two
turns. These are purchases, and a city may appear more than once. The open
question is whether the timing and choice of city justify the population cost.

## A selected technology can stand still

On Tiny pangaea seed 73014, the baseline finished second as Zululand.
It held 26 cities, 220 units and 27 technologies. Germany won on score
with 18 cities, 108 units and 74 technologies. All four seats reported
zero `research_stalled_turns`. That check asks whether a seat has
selected a technology.

At every ten-turn checkpoint from 320 through 400, Zululand still had
86 progress toward Education. A repeat with every turn recorded showed
**89 consecutive turns of zero science**, from accounting turns 318
through 406. The seat was in Monarchy throughout. On 344 Sonata recorded
32 gold and upkeep of 112 for units and 46 for buildings. It put 90%
into tax and 10% into luxuries. A shortfall cost an Impi on 374. On
407 Sonata allocated 60% to science, produced 70 and reached 156 progress.
The next rate decision put science back at zero.

Keep the time labels separate. In the snapshot for game turn 408, the
current science rate is already zero, while the last completed accounting
turn is 407 and its output was 70. Check `science_output.turn` before
matching the amount to a rate decision.

The [seats analyzer](HEADLESS_ANALYTICS.md) now reports actual production
and the longest stretch with zero science while alive with cities. Use
these alongside the research target, treasury, government and war history.
The original target check and all its thresholds remain in force.

| Policy in seat 1 | Score at 200 | Science through 200 | Zero output / observed turns, full game | Longest zero streak | Final techs |
|---|---:|---:|---:|---:|---:|
| Built-in Sonata | 426 | 1,898 | 241 / 540 | 89 | 27 |
| `growth-first` | 309 | 2,204 | 85 / 336 | 38 | 24 |
| Classic | 375 | 3,050 | 7 / 534 | 6 | 42 |

Germany won all three games. The `growth-first` seat was eliminated.
In the common first 200 turns, the baseline scored 51 points more than
Classic but produced 1,152 less science. Only two of its 19 zero-output
turns in that window were in anarchy. Separate the cost of a revolution
from long periods of low research under an established government.

For this check, all three games were repeated with a checkpoint every
turn. Independent counts from the snapshots matched the analyzer for
all 12 seats. Final saves, retained event streams and all 176 snapshots
shared with the earlier runs were byte-identical. The fresh 24-map
comparison also has the new counts. Earlier development panels predate
this measure and their science counts are blank.

### Wealth and research on turn 319

The [short replay](SONATA_PROFILES.md#check-one-research-decision) starts
from the turn-318 save for Zululand on seed 73014. Both runs used the
engine forecast for seat 1. Only `science-recovery.toml` enabled
`flexible_science`. The release comparison took 19.6 seconds in total.

| Accounting turn | Control science | Recovery science | Control gold | Recovery gold | Education progress with recovery |
|---:|---:|---:|---:|---:|---:|
| 318 | 0 | 0 | 218 | 218 | 86 |
| 319 | 0 | 36 | 263 | 223 | 122 |
| 320 | 0 | 36 | 307 | 230 | 158 |

Turn 318 used the saved rates. On 319, before assigning entertainers,
eight cities were in disorder. At 30% science and 10% luxury, the
forecast showed a loss of 58 gold even after counting Wealth. Once the
cities were calm the same rates projected a gain of 16 gold, including
76 from Wealth. With 218 gold on hand, even losing all 76 would leave
158 gold, well above the 33-gold reserve. The adjustment left long-term
upkeep limits unchanged. Later orders affected the outcome. The turn
actually produced 36 science and added 5 gold to the treasury.

Counting Wealth before calming the cities had produced zero science in
the same replay. The control's snapshots and events matched across
attempts. Both policies kept 35 cities and ended with 205 units, with
no forced upkeep losses or reported agent faults. The next decision on
321 falls outside the observed production window. This checks the start
of the stall only. It cannot establish sustained recovery or a win-rate
effect.

**Merge check with the Conquests resource yields.** After integrating
`641c8c52`, the same turn-318 save and profiles produced 0 science for
the control and 73 for recovery (0, 36, 37). Education reached 159.
The control ended with 318 gold and recovery with 239, a difference of
79 gold. Both kept 35 cities and finished with 207 units, with no forced
upkeep losses or agent faults. The earlier table records the rules at
`1ea1296f`. Using the save held the map fixed across the rules change.

## Where the siege units went

Six Tiny starts (5, 7, 12, 23, 31, 42) contained all nine original campaigns
with a siege unit. Each was replayed uninterrupted for 250 turns with a
snapshot every turn. The retained events matched the original 200-turn
prefix after removing the two new trace annotations. The comparison used the
last recorded event sequence because two steps can share a game turn number.

Match `siege_ids` in each launch to the unit positions and the attacker IDs
in bombardment events. There were 20 assignments of 17 distinct units.
An arrival here means a turn-end observation at most one step from the
target, including the target tile. A unit could move between observations.
Ten assignments reached that range. Among those, the median time from
launch to first observation there was 10 turns.

| What the snapshots and events showed | Campaigns | Captures | Withdrawals |
|---|---:|---:|---:|
| No assigned siege unit observed adjacent | 4 | 1 | 3 |
| Reached the city without firing at it | 2 | 0 | 2 |
| Fired at the city | 3 | 3 | 0 |

All nine resolved by game turn 216. Three captures were already visible at
the original cutoff. Only one more followed, on seed 12, where a Catapult
reached the target on 214, fired on 215 and the city fell on 216. Another
campaign there captured on 198 with both assigned Catapults still at least
16 steps from the target. These small, selected groups cannot establish that
firing caused a capture.

The two campaigns that reached the target without firing failed for different
reasons. On seed 5, plan 95 withdrew when its expected kills fell to 0.47
against one visible defender, below the 0.60 hold threshold. On seed 7, the
target stayed at size two. The AI protects that population from bombardment
unless Walls take the shot. Siege imagining chose to wait on turns 201–207,
then attack on 208. The plan lost both attackers and withdrew on 209.
Increasing production alone would leave those decisions intact.

### The six starts at 250 turns

Each policy played all six from the start. Counts include new campaigns
and launches without siege units. A capture here means the campaign took
its intended target. Other city transfers are recorded separately.

| Policy | Score | Techs | Cities lost | Launches | Captured | Withdrew | Destroyed | Open | City bombardments |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Built-in | 2,957 | 136 | 7 | 46 | 10 | 31 | 1 | 4 | 4 |
| `siege-off` | 3,016 | 133 | 20 | 35 | 9 | 26 | 0 | 0 | 3 |
| `hold_share = 0.45` | 2,957 | 133 | 8 | 49 | 9 | 34 | 1 | 5 | 33 |

Turning off siege forecasting gained 59 points in total and 2.5 at the
median. It also added two losses on seed 7, six on 23 and five on 31.
Seed 7 gained a growth warning. Both policies missed the growth check on
42. The lower hold threshold cleared that warning and gained 47 points on
42, offset exactly by losses on 5 and 12.

One game accounts for 30 of the lower threshold's 33 city bombardments.
On seed 42, plan 47 fired 27 times against city 3 and expired on turn
220 with 15 survivors. Plan 49 fired three times at city 9 and took it on
230. Count distinct campaigns, targets and outcomes alongside shots. More
shots can reflect a battle that is taking too long.

### Testing a decision from the same position

A change at the start of seed 7 alters the history well before plan 63.
To isolate the forecast, save after 199 turns and change the policy only
on reload. In both of these case studies the baseline continuation matched
the uninterrupted plan trace and final snapshot after excluding the
research and lifecycle counters accumulated since the report began.

| Start and switch | Outcome of the active campaign | Score at 250 | Cities held |
|---|---|---:|---:|
| Seed 7, built-in after 199 | Withdrew on 209 with two survivors | 479 | 13 |
| Seed 7, experimental reply model after 199 | Captured on 205 with four survivors | 487 | 15 |
| Seed 7, `siege-off` after 199 | Captured on 202 with four survivors | 484 | 15 |
| Seed 5, built-in after 207 | Withdrew on 209 with eight survivors | 671 | 16 |
| Seed 5, `campaign.hold_share = 0.45` after 207 | Withdrew on 211 with ten survivors | 663 | 14 |

On seed 5 the lower threshold bought two turns. On turn 210 two more
siege units were still eight and sixteen steps away. The forecast fell
from 0.47 to 0.39, the force withdrew without firing and the seat lost two
other cities before turn 250.

On seed 7 the forecast valued waiting at 40 and attacking at −6.7 on
turn 201. It compared an attack now against waiting **once** before
attacking. The AI repeated this calculation every turn, so it could keep
postponing the choice. The simulated opponent also sends adjacent units
out to fight, including a city's only defender. In the actual game Archer
244 remained fortified there at every turn-end observation from 200 to
208. One successful immediate attack cannot settle which move has the
better expected value.

**Forecast experiment.** In a separate build the imagined opponent
kept its last visible city defender home. This changed neither the
real opponent nor the search budget. In the same position on seed 7 the
forecast first changed on turn 201. Sonata waited three times and captured
on 205. But the change affected 11 of 108 staged event streams and broke
`sonata-strike-force` at seed 42. There the turn 44 value of waiting fell
from 60 to 33.3 against 40 for an immediate attack. All three units were
lost and the target stayed in rival hands. The original took it on 48.

Starting the experimental build from turn one on the six siege maps
added 16 points in total by 250 turns. Captures fell from ten to seven,
losses rose from seven to 18, and technologies fell from 136 to 133. On
seed 7 the first difference came on turn 108, long before the checkpoint
test. The score rose by 29 but the seat lost two more cities and failed
the growth check. On 12, losses fell by two but captures halved from six
to three and score fell by 38.

Four more starts were checked at 200 turns. Only seed 8 had a different
score, down 22 with one fewer loss. Seed 15 had a different forecast but
no change in retained non-agent events. Seeds 64 and 10 matched throughout.
Seed 10 was a control without siege imagining in either run. These maps
were chosen for diagnosis. The experimental change is excluded from the
branch. Keep both the turn 199 save and the failed staged case for testing
future forecasts against more than one plausible response.

## Air and sea activity in complete games

Across the 29 complete games with a Sonata seat, eight such seats
were observed with Flight, three built fixed-wing aircraft and two
recorded air strikes. They produced seven aircraft and reported 18
strikes. Classic seats have no agent traces, so a blank strike count
for Classic gives no evidence about how often its aircraft acted.

Distinguish learning Flight, producing an aircraft and using it. On
73015, Scandinavia under built-in Sonata first showed Flight at 490
simulated turns and built no fixed-wing aircraft. On 73016, Spain under
the same policy first showed Flight at 530. It built one aircraft on
game turn 531 and recorded air strikes on 533, 535, 536 and 537. The
first checkpoint with a technology can come after its acquisition.

The 11 fleet departure reports came from nine plans. On 73019, a
single plan recorded three departures. Just one plan recorded a
landing. On 73018, the Dutch landed four units on 345 and withdrew
on 346 after taking losses. The other eight plans ended because of
peace, expiry or a reassessment of the risk. Keep the staged naval
tests. These games provide little evidence about sustained overseas play.

Spain with `growth-first` on 73016 sailed twice with six units aboard
each time. Plan 471 sailed on 320 and ended with peace on 333. Plan
717 sailed on 382 and expired on 393. Both reported six survivors
and neither recorded a landing. There were seven `fleet_home` reports
in the game. That count can include plans cancelled before departure.
Pair each departure and landing by campaign plan and check how many
units actually reached the shore.

## Replays and runtime

The old seed 10 mixed game diverged after loading a 120-turn save. Classic
workers lost the marker that they had already started a task, even when they
had no destination. A separate replay also needed live movement orders.
Version `0x3F` stores worker task IDs and restores live orders in all-computer
games. A `0x3E` save loads with an empty task set. For equivalence checks,
regenerate old checkpoints. Interactive saves keep their existing route
cancellation behaviour. Earlier binaries cannot open a new `0x3F` save.
A real `0x3E` checkpoint from seed 10 loaded, ran another five turns and
saved in the new format.

The new direct and resumed campaign bytes matched in each of these tests.
All used the Tiny preset. On seed 10 the explicit baseline file also produced
identical events, snapshots and save bytes to the built-in settings at 120 turns.

| Seed | Landform | Controller and seat | Save at | Resume for |
|---|---|---|---:|---:|
| 10 | Continents | Sonata in seat 1 | 120 | 20 and 80 |
| 10 | Continents | All Classic | 120 | 20 |
| 7 | Pangaea | `science-50` in seat 2 | 88 | 68 |
| 71003 | Archipelago | `calm-garrison` in seat 2 | 90 | 85 |
| 71007 | Continents | Sonata in seat 2 | 160 | 40 |
| 71411 | Pangaea | Four Sonata seats | 70 | 40 |

A four-Sonata test on Tiny pangaea seed 71411 used
different policies in every seat, including settings near both limits.
All four policies survived a 70 + 40 replay and the final save matched
110 uninterrupted turns.

For Tiny continents seed 71001, seat 0, constructing legal city menus took
about 87% of a profiled three-turn replay after 200 turns. Sharing the menus
within a seat between commands cut the builds from 4,557 to 81. In three
unprofiled runs per build, median CPU time for that segment fell from 19.41
to 1.62 seconds. All six emitted identical events. In a separate uninterrupted
200-turn run per build, CPU time fell from 156.16 to 42.02 seconds. Both
ended with 480 points, 21 cities, 26 technologies and 92 units. These are
measurements on one busy map. Other maps and machines can differ. A
subsequent uninterrupted Sonata game on the same map reached cultural
victory after 517 turns. The Romans finished with 1,331 points and 20
cities, despite Portugal holding 33. In the matched all-Classic game the
Romans finished second on 970 points. Sumeria won on score with 1,653
at the 540-turn limit.

## Priorities for the next iteration

1. **Measure relief timing.** Use 71007 after 160 turns and 73020
   as stress cases. For every warning, record the turn help could
   actually arrive, the strength present when the attacker arrives
   and what the relief units left behind. Include successful holds in
   the denominator. The current counts describe only cities lost.
2. **Test research recovery.** Use 73007 and 73014 to compare the
   expected and realized cost of maintaining units and buildings.
   Measure time to resume positive output, cities lost and forced
   upkeep losses together. A higher fixed floor alone had mixed results.
3. **Separate the opening decisions.** Vary the minimum population
   after a Settler independently from the period of protection. Keep
   the original failures as regression cases and check the third and
   fourth founding dates.
4. **Test promising changes on new maps.** The 24 fresh maps are now
   development evidence. Reserve different seeds for the next decision.
   Include other map sizes and opponents, then play to victory. All
   strength comparisons here used Tiny maps and three Classic rivals.
   The four-Sonata replay checks persistence only.

## Reproducing the tests

Run from the repository root. Each comparison needs a new output directory.
An exit status of 1 records failed checks in the harness or new failures in
the comparison. Keep the failed cases in the analysis.

```sh
scripts/check-sonata.sh --jobs 2 --out /tmp/sonata-reference \
  --seeds 9,10,16,42,7,99,1,3,5,11,13,17,23,31,64,2,4,6,8,12,14,15,18,19

# Brace expansion in the following examples requires Bash.
profiles=data/agents/sonata
python3 scripts/compare-sonata.py --out /tmp/sonata-economy \
  "$profiles"/{science-30,science-50,calm-garrison,siege-cost,siege-off}.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-openings \
  "$profiles"/{defer-wonders,early-growth,early-withdrawal,revolution-fund,lean-front,bolder-launch,diplomatic,defensive}.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-failures --seeds 9,10,16 \
  "$profiles"/{defer-wonders,early-growth,early-withdrawal,revolution-fund,lean-front,bolder-launch}.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-stress --classic \
  --seeds 9,10,16,71007 --seats 1,1,1,2 \
  "$profiles"/{growth-first,lean-front,calm-garrison,defensive}.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-fresh --classic \
  --seeds "$(seq -s, 73001 73024)" --seats 0,1,2,3 \
  --landforms continents,pangaea,archipelago \
  "$profiles"/{growth-first,defer-wonders,early-growth,calm-garrison,science-50,diplomatic,defensive}.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-finals --classic \
  --seeds "$(seq -s, 73013 73024)" --seats 0,1,2,3 --turns 540 \
  --landforms continents,pangaea,archipelago "$profiles"/growth-first.toml
printf 'version = 1\nname = "hold-45"\n[campaign]\nhold_share = 0.45\n' >/tmp/hold-45.toml
python3 scripts/compare-sonata.py --out /tmp/sonata-sieges --turns 250 \
  --seeds 5,7,12,23,31,42 "$profiles"/siege-off.toml /tmp/hold-45.toml

# Vary the city threshold and rest period on the 15 known starts.
tmp=$(mktemp -d)
for pair in 3-20 4-10 3-10 2-10; do
  cities=${pair%-*}
  rest=${pair#*-}
  printf 'version = 1\nname = "growth-%s-rest-%s"\n[expansion]\nsettler_leaves_from = %s\ncitizen_rest_turns = %s\n' \
    "$cities" "$rest" "$cities" "$rest" >"$tmp/$pair.toml"
done
python3 scripts/compare-sonata.py --out /tmp/sonata-population \
  --seeds 9,10,16,42,7,99,1,3,5,11,13,17,23,31,64 \
  "$tmp/3-20.toml" "$profiles/early-growth.toml" "$tmp"/{4-10,3-10,2-10}.toml
```

For a change to the Education decision, use the
[three-turn saved replay](SONATA_PROFILES.md#check-one-research-decision).
The following command documents the historical full-streak measurement.
The analyzer observes every turn regardless of checkpoint frequency.
Writing every turn here makes the timing easy to verify from the lean
snapshots.

```sh
cargo build --offline --release --no-default-features --features scenarios --bin headless_sim
out=$(mktemp -d)
target/release/headless_sim --seed 73014 --map-size tiny --landform pangaea \
  --seat-agent 1=sonata --turns 407 --checkpoint-every 1 \
  --trace-buffer-events 40000 --trace-max-events 250000 --trace-max-bytes 134217728 \
  --analytics government,seats --report-detail lean --report "$out/game.json"
jq '.analytics.metrics["seats.civilizations"][] |
    select(.id == 1) | {research_stalled_turns, science}' "$out/game.json"
jq -c '.research.civilizations[] | select(.owner == 1) |
    select(.science_output.turn == 317 or .science_output.turn == 318 or
           .science_output.turn == 406 or .science_output.turn == 407) |
    {science_output, current_technology_id, progress}' \
    "$out/$(jq -r '.evidence.snapshots.path' "$out/game.json")"
```
