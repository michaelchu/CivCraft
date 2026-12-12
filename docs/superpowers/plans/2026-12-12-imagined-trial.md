# Imagined-game trial (Task 3): the owner's decision note

**Question.** Can the game's real rules run on an "imagined game" built only from what one
player knows, and is it fast enough to use? An agent would use one to try out plans before
committing to them.

**Short answer**
- **It works.** The rules ran in all 12 positions tried without a crash: 2 map sizes × 3
  seeds × turns 200 and 400.
- **Speed is the issue late in the game.** The suggested line was 20 imagined turns in under
  1 second. All six turn-200 positions pass. At turn 400:
  - 3 positions pass easily, at 0.14 to 0.31 s.
  - 1 passes narrowly, at 0.89 s.
  - 2 fail: 1.11 s and 1.25 s. These are the large empires that know most of the map.
- **Cost per agent player.** 20 imagined turns cost up to about 1.7 times a whole real game
  turn, for each agent player, every turn. 10 imagined turns cost up to about 0.85 times.
- **Recommendation: go, with a budget of 10 imagined turns per agent player per real turn.**
  Raise it to 20 only if Task 10 makes the city happiness calculation cheaper (see below).
  Fix item 1 under "What Task 10 must do differently" first.
- **These costs are lower bounds.** In every run the imagined player was given no orders.
  The cost of carrying out an agent's orders (path finding, combat) was not measured.
- **Hidden information.** The trial checked four kinds of hidden change: the dice, a rival's
  treasury and research, a rival unit the player never saw, and the id counters. None of them
  leaked. Two known leaks in this trial's builder were confirmed: a rival's private
  diplomatic data, and resources the player cannot see yet. Both are listed below.

## Timings

- Release build, measured while the machine was otherwise quiet. No compiler was running in
  any of 52 checks during the runs.
- **Total** is the time to build the imagined game plus 20 turns. Each value is the median of
  5 runs. Runs agree within 0.5%. Between separate
  sessions on another day, expect about 7% drift: an earlier session measured 0.96 s where
  this one measured 0.89 s.
- **× real turn** compares that total with one real turn of the same game, where all eight
  computer players move (the average of the 20 turns before the position).

| Map | Seed | Turn | Agent's empire (cities / share of map known) | **Total, 20 turns** | Worst single turn | Real turn | × real turn |
|---|---|---|---|---|---|---|---|
| Small | 42 | 200 | 20 / 21% | 0.22 s | 23 ms | 0.20 s | 1.1 |
| Small | 42 | 400 | 26 / 99% | **0.89 s** | 53 ms | 0.75 s | 1.2 |
| Small | 7 * | 200 | 18 / 29% | 0.19 s | 16 ms | 0.19 s | 1.0 |
| Small | 7 * | 400 | 28 / 93% | **1.11 s** | 105 ms | 0.66 s | 1.7 |
| Small | 99 | 200 | 7 / 27% | 0.19 s | 18 ms | 0.14 s | 1.4 |
| Small | 99 | 400 | 8 / 31% | 0.14 s | 12 ms | 0.43 s | 0.3 |
| Standard | 42 | 200 | 6 / 31% | 0.30 s | 18 ms | 0.27 s | 1.1 |
| Standard | 42 | 400 | 9 / 37% | 0.21 s | 14 ms | 0.88 s | 0.2 |
| Standard | 7 | 200 | 12 / 15% | 0.16 s | 18 ms | 0.25 s | 0.7 |
| Standard | 7 | 400 | 16 / 31% | 0.31 s | 18 ms | 0.76 s | 0.4 |
| Standard | 99 | 200 | 16 / 15% | 0.19 s | 12 ms | 0.40 s | 0.5 |
| Standard | 99 | 400 | 18 / 99% | **1.25 s** | 118 ms | 1.24 s | 1.0 |

\* In Small seed 7, player 0 is destroyed by turn 200, so the trial used player 1 (the first
one still alive). The imagined game is always built for player 0 where it is alive.

**Which late positions pass with margin.**
- Pass easily: the three turn-400 positions where the player knows about a third of the map
  (Small 99, Standard 42, Standard 7). They take a third or less of the time allowed.
- Pass narrowly: Small 42, which knows 99% of the map. It has 11% to spare, about the size of
  day-to-day drift.
- Fail: Small 7, which knows 93% of the map, and Standard 99, which knows 99%.

The rule of thumb is that cost follows how much of the world the player knows (its own cities
plus every rival city it remembers), not the turn number. Larger and Huge maps were not tried.
They could cost more, where empires grow larger and know more of the map.

**What these runs include.** Nobody gives the imagined player orders and no rival moves its
units, but this is not "nothing happens":
- Rival cities the player remembers still grow and build.
- Barbarians still plan and move.
- The player's units with standing orders and its automated units carry them out.
- Its cities repeat their last build.

A real agent will also give orders in its imagined games, which costs extra (path finding and
combat) and was not measured.

**Where the time goes.**
- In the slow positions, the city happiness calculation (`city_mood.effect_stage`) takes 44
  to 60% of each imagined turn. It runs for remembered rival cities too.
- Next come unit path finding (from barbarians and standing orders: 23% in Standard 99),
  city processing, and refreshing sight.

The first version of this note also timed a run with the classic AI playing the imagined
player (0.6 to 9.9 s). That measures the classic AI's own planning, not the cost of carrying
out an agent's orders. It would only apply if Task 10's default decisions ran classic-AI
routines, which the spec forbids. It has been dropped as a guide.

## Budget for Task 10, derived from the numbers above

- **One imagined turn costs** on average 62 ms in the largest position tried, and its worst
  single turn took 118 ms. That average is 5 to 8% of a real all-AI turn at turn 400.
- **The cost is per agent player, per real turn.** It adds to the normal turn and multiplies
  with the number of agent players. Two agent players with budget 20 would add up to about
  3.4 real turns of work to every turn. Bigger maps and bigger empires raise it further.

| Budget per agent player | Slowest position, per real turn | As a share of one real turn |
|---|---|---|
| 10 imagined turns | about 0.6 s (estimate: half the 20-turn total) | up to 0.85 × (estimate) |
| 20 imagined turns | about 1.25 s (measured) | up to 1.7 × (measured) |

Both rows are lower bounds. The runs gave the imagined player no orders, and the cost of
carrying out an agent's orders (path finding, combat) was not measured.

**Recommended: 10.** It is enough for one 10-turn look-ahead, or two 5-turn comparisons, per
turn. Because the runs gave no orders, the real cost with an agent giving orders will be
higher. Raise it to 20 only after the city happiness cost is cut (see item 6 below).

## Did the rules run on a partly known world?

Yes, with no crash in any position. The trial found these problems (the trial worked around
each one in its own code and changed no product code):

1. **The game ends immediately when no rival is known.** If the player knows of no living
   rival, the conquest check sees only one civilization left and ends the game on the first
   advance: "One civilization remains" at turn 2 of a turn-1 game. Switching off conquest
   victory in the imagined game only fixes it: 20 turns then advance normally. This did not
   happen at turns 200 and 400 because rival cities were known in every case.
2. **Rivals with nothing known would be announced destroyed.** The trial marks such rivals
   as already gone when it builds the game.
3. **Remembered borders can point to an unknown city.** Remembered tiles can name a rival city
   that is not in the imagined game (2 to 124 tiles per position). The trial clears those
   tiles' owners.
4. **World-wide facts the player lacks.** Religion claims, built wonders and "first in the
   world to discover" all read global records. In an early run the imagined player founded
   Buddhism, which had already been founded in the real game. It could equally build a wonder
   already built elsewhere, or roll for a scientific Great Leader for an advance that is not
   actually new.
5. **Computer-player code runs inside the imagined game even when nobody controls its player.**
   - Barbarian planning (`plan_player(BARBARIANS)`) always runs.
   - The worker phase (`run_worker_phase`) runs for every living player.
   - `share_threat_routes` and the automated units of the presented player also run.
   - The profile shows `ai.first_activity.tech_wants`, `ai.ground_invasions` and `ai.units`
     spans.
   - This breaks the spec's "no AI of any kind inside". It is not a crash.
6. **Sight is only kept for the presented player.** Live sight is computed only for the player
   on screen. Building from player 1 meant switching the on-screen player on a copy of the real
   game first. Task 7's per-agent sight removes the need.
7. **The player's own spy reports on invented cities.** Diplomatic relations are copied with
   their private fields, including the player's spy. In the imagined game that spy produced an
   "Intelligence report" about a reconstructed rival city whose contents were invented.
8. **Default decisions drift.** The player's cities keep repeating
   their last unit. In Small seed 42 at turn 200 it went from 106 to 167 units and its
   treasury ran down from 113 to 0. Predictions are only as good as the defaults Task 10's
   `ImaginedBrain` provides.

## Hidden-information test

Each change below was made to a copy of the real game (Small seed 42, turn 200). The trial then
compared the two imagined games in two ways:
- the whole built game: tiles, cities, units, player records, diplomatic relations and id
  counters;
- the player's own state after 20 imagined turns.

| Change to the real game | Built game the same? | After 20 turns the same? | Verdict |
|---|---|---|---|
| Dice advanced | yes | yes | no leak (asserted) |
| A rival's treasury +5000, research +300 | yes | yes | no leak (asserted) |
| A rival unit on a tile the player never saw | yes | yes | no leak (asserted) |
| Id counters advanced | yes | yes | no leak (asserted) |
| A rival's planted spy, embassy and military-plan timer in its relation with the player | **no** | yes | **leak** (known, reported) |
| A resource the player cannot see yet (it lacks the advance), on a tile in sight | **no** | yes | **leak** (known, reported) |
| Control: the player's own city food +7 (a change it can see) | no | no | detected, as it should be |

- The same build run twice is identical.
- The two leaks reach the built game but did not change the player's own results within 20
  turns. They are still leaks: an agent reading the imagined game could see them.
- Remembered tiles also carry resources the player cannot see yet, from when the tile was
  last in sight.
- Not tested: rival cities' private details. The builder copies only a remembered city's
  position, name, size and owner, by construction.

## Every world-wide field and how it was filled

Built field by field with an explicit struct literal; nothing was copied from the real game
as a whole.

| Field | Filled from |
|---|---|
| tiles | Live tile where the player sees it now. Its remembered copy where it knows the tile. **Unseen tiles: bare grassland**, altitude 0, no river, resource or hut. `known_by` is reset to this player only. Resources the player cannot see yet are kept: a leak. |
| cities | The player's own cities in full. Rival cities it remembers: position, name, size and owner only, everything else at new-city defaults. These rival cities are processed each turn: they grow and build. |
| units | The player's own units in full. Rival units it sees now (normal sight layer only): kind, position, hit points and veteran rank, with real ids. They receive no orders. A transport that is not in the game is removed from its cargo. |
| players | The player's own record (treasury, rates, research, government). Each rival: name, civilization and starting advances, Despotism, no gold, inert. Barbarians: the standard empty record. A rival with nothing known is marked destroyed. |
| world seed, map seed, dice | Fixed new values, never read from the real game |
| id counters | Highest known unit id and city id, plus 1. Notification ids start at 1. |
| global advances | Union of the advances in the player records above (its own plus the rivals' assumed starting ones) |
| completed wonders | Great wonders in the player's own cities only |
| diplomacy | Only the player's own pairings. Trust, grievances and pending offers are reset. Private fields (embassy, spy, military plans) are copied whole because the trial cannot reach them: a leak. |
| trade routes | Routes between two of the player's own cities only |
| goto orders, governors, city founders | The player's own units and cities only |
| turn, year, year-0 flag, game settings, map size and wrap | Copied: public knowledge |
| religion, space race, climate, volcanoes, colonies, barbarian camps, conquests, outbreaks, AI memory, notifications, celebrations, Zeus/Templar clocks | Empty or fresh defaults |
| scores, sight, border ownership, list order, armies | Recomputed by the rules after building |

## What Task 10 must do differently

1. **Victory checks.** Switch off conquest victory in the imagined game (or treat assumed
   rivals as alive), and decide whether the other victory checks run.
2. **No computer-player code inside.** Barbarians, the worker phase, threat routes and
   automated units must be gated, or the imagined game must have no barbarian player. This
   also saves path-finding time.
3. **Assumptions for world-wide facts.** Add fields for religions already founded, wonders
   already built and advances known somewhere, filled from the player's knowledge. Otherwise
   the player can found a religion or build a wonder that is already taken.
4. **Copy only what a person could see.**
   - Hide resources whose reveal advance the player lacks, in live and remembered tiles.
   - Build diplomatic relations from public fields only, through a new constructor.
   - Read only what a person could see from remembered cities. The stored copy holds the full
     city record.
5. **An explicit struct literal for `Simulation`.** Keep the explicit literal, never
   `..Default::default()`, so that any new field added to `Simulation` fails to compile until
   someone decides how to fill it.
6. **Speed.** Most of the cost is the city happiness calculation and processing remembered
   rival cities. Skipping processing for inert rivals' cities, caching happiness results
   within a turn, or both, is what would make a budget of 20 affordable.
7. **Budget counting.** Count imagined turns per agent player per real turn, as the spec says.
   Start at 10.
8. **Building from any agent player** needs Task 7's per-player sight. The trial had to switch
   the on-screen player on a copy.

## About the trial code

`crates/civcraft-sim/src/sim/imagined_trial.rs` on branch `ai-interface/task-3`; throwaway, not
for merge. All its tests are `#[ignore]`. Run them with:

`cargo test --release -p civcraft-sim imagined_trial -- --ignored --nocapture --test-threads=1`

fmt, clippy and the layering test pass. The full `scripts/check-rust.sh` test suite was not
run on this throwaway branch. The only change outside the new file is the `mod` line in
`sim.rs`, and the new tests are all ignored.
