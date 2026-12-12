# Imagined-game trial (Task 3): the owner's decision note

**Question.** Can the game's real rules run on an "imagined game" built only from what one
player knows, and is it fast enough to use? An agent would use one to try out plans before
committing to them.

**Answer.** It works: the rules ran in all six positions without a crash. Speed is borderline
late in the game. 5 of 6 runs pass the suggested line (20 turns in under 1 second); one misses
it narrowly.

**Recommendation: go**, with a budget of **20 imagined turns per real turn** and the fixes
listed under "What Task 10 must do differently". The game ending at once when no rival is
known (item 1) must be fixed.

## Results

Small map, release build, measured while the machine was otherwise quiet (no other compiler
running during any timed run, checked every 15 seconds). These numbers are final, not
provisional.

The imagined game's own player does nothing on its own, as the spec requires ("no AI inside").
**Total** is the time to build the imagined game plus the time to advance it 20 turns.

| Seed | Turn | Build | Time per turn (avg / worst) | **Total for 20 turns** | Under 1 s? |
|---|---|---|---|---|---|
| 42 | 200 | 2.6 ms | 12.9 / 26.7 ms | **0.26 s** | yes |
| 42 | 400 | 5.8 ms | 47.6 / 57.2 ms | **0.96 s** | yes, just |
| 7 * | 200 | 1.7 ms | 10.5 / 17.8 ms | **0.21 s** | yes |
| 7 * | 400 | 5.1 ms | 60.2 / 113.1 ms | **1.21 s** | **no** |
| 99 | 200 | 2.5 ms | 10.4 / 20.1 ms | **0.21 s** | yes |
| 99 | 400 | 3.1 ms | 7.7 / 13.4 ms | **0.16 s** | yes |

\* In seed 7, player 0 is already destroyed by turn 200, so the trial used player 1 (the
first one still alive).

For comparison, here is one real game turn, with all eight computer players thinking:

| Seed | Turn 200 | Turn 400 |
|---|---|---|
| 42 | 0.23 s | 0.81 s |
| 7 | 0.20 s | 0.71 s |
| 99 | 0.15 s | 0.46 s |

The first table is a best case, because nobody in the imagined game decides anything. A real
agent will give orders in it, so the trial also ran a pessimistic version in which the classic
AI plays the imagined player every turn:

| Seed | Turn 200 | Turn 400 |
|---|---|---|
| 42 | 2.1 s | 7.1 s |
| 7 | 1.5 s | 9.9 s |
| 99 | 0.6 s | 0.65 s |

So the cost of 20 imagined turns sits somewhere between the first table and this one,
depending on how much the agent does in them.

**What drives the cost.** It grows with the size of the known world, not with the turn number.
Seed 99's player at turn 400 has 8 cities and knows 31% of the map, so it is fast. The players
in seeds 42 and 7 have 26 to 28 cities, know 93% or more of the map, and remember 30 to 47
rival cities. In the slow cases, about 60% of each imagined turn is the city happiness
calculation (`city_mood.effect_stage`), which runs for rival cities too. The next biggest
costs are refreshing sight and processing cities.

## Did the rules run on a partly known world?

Yes. Over 120 imagined turns (6 positions × 20), plus the pessimistic runs, nothing crashed.
The trial found these problems (the trial worked around each one in its own code and changed
no product code):

1. **The game ends immediately when no rival is known.** If the player knows of no living
   rival, the conquest check sees only one civilization left and ends the game on the first
   advance: "One civilization remains" at turn 2 of a turn-1 game. Switching off the conquest
   victory in the imagined game only fixes it: 20 turns then advance normally. This did not
   happen at turns 200 and 400 because rival cities were known in every case.
2. **Rivals with nothing known would be announced destroyed.** The trial marks such rivals
   as already gone when it builds the game.
3. **Remembered borders can point to an unknown city.** Remembered tiles can name a rival city
   that is not in the imagined game (2 to 124 tiles per position). The trial clears those
   tiles' owners.
4. **World-wide facts the player lacks.** Religion claims, built wonders and "first in the
   world to discover" all read global records. In one pessimistic run the imagined player
   founded Buddhism, which had already been founded in the real game. It could equally build
   a wonder already built elsewhere, or roll for a scientific Great Leader for an advance
   that is not actually new.
5. **Computer-player code runs inside the imagined game even when nobody controls its player.**
   - Barbarian planning (`plan_player(BARBARIANS)`) always runs.
   - The worker phase (`run_worker_phase`) runs for every living player.
   - `share_threat_routes` and the automated units of the presented player also run.
   - The profile shows `ai.first_activity.tech_wants`, `ai.ground_invasions` and `ai.units`
     spans in the imagined runs.
   - This breaks the spec's "no AI of any kind inside". It is not a crash.
6. **Sight is only kept for the presented player.** Live sight is computed only for the player
   on screen. Building from player 1 meant switching the on-screen player on a copy of the real
   game first. Task 7's per-agent sight removes the need.
7. **The player's own spy reports on invented cities.** Diplomatic relations are copied with
   their private fields, including the player's spy. In the imagined game that spy produced an
   "Intelligence report" about a reconstructed rival city whose contents were invented.
8. **Default decisions drift.** With nobody deciding, the player's cities keep repeating
   their last unit. In seed 42 at turn 200 it went from 106 to 167 units and its treasury
   ran down from 113 to 0. Predictions are only as good as the defaults Task 10's
   `ImaginedBrain` provides.

**Hidden information did not leak** in the trial's own test. Two real games were made to
differ only in things the player cannot know:

- the dice;
- one rival's treasury and research;
- an extra rival unit on a tile the player never saw;
- the id counters.

After 20 imagined turns the player's cities, units, treasury and research matched exactly.
The same build run twice also gives the same result.

## Every world-wide field and how it was filled

Built field by field with an explicit struct literal; nothing was copied from the real game
as a whole.

| Field | Filled from |
|---|---|
| tiles | Live tile where the player sees it now. Its remembered copy where it knows the tile. **Unseen tiles: bare grassland**, altitude 0, no river, resource or hut. `known_by` is reset to this player only. |
| cities | The player's own cities in full. Rival cities it remembers: position, name, size and owner only, everything else at new-city defaults (no buildings, no stores). |
| units | The player's own units in full. Rival units it sees now (normal sight layer only): kind, position, hit points and veteran rank, real ids, standing still. A transport that is not in the game is removed from its cargo. |
| players | The player's own record (treasury, rates, research, government). Each rival: name, civilization and starting advances, Despotism, no gold, standing still. Barbarians: the standard empty record. A rival with nothing known is marked destroyed. |
| world seed, map seed, dice | Fixed new values, never read from the real game |
| id counters | Highest known unit id and city id, plus 1. Notification ids start at 1. |
| global advances | Union of the advances in the player records above (its own plus the rivals' assumed starting ones) |
| completed wonders | Great wonders in the player's own cities only |
| diplomacy | Only the player's own pairings, with pact, first contact and war start. Trust, grievances and pending offers are reset. Private fields (embassy, spy, military plans) are copied whole because the trial cannot reach them; a leak to fix. |
| trade routes | Routes between two of the player's own cities only |
| goto orders, governors, city founders | The player's own units and cities only |
| turn, year, year-0 flag, game settings, map size and wrap | Copied: public knowledge |
| religion, space race, climate, volcanoes, colonies, barbarian camps, conquests, outbreaks, AI memory, notifications, celebrations, Zeus/Templar clocks | Empty or fresh defaults |
| scores, sight, border ownership, list order, armies | Recomputed by the rules after building |

## Suggested budget for Task 10

**20 imagined turns per real turn**, shared by every imagined game and copy in that turn (the
spec's counted budget).

With nobody deciding, that costs 0.2 s early. Late in the game it costs up to about 1.2 s for a
large empire, which is about what one real all-AI turn costs at turn 400. If agent games turn
out too slow, the next step down is **10**.

## What Task 10 must do differently

1. **Victory checks.** Switch off conquest victory in the imagined game (or treat assumed
   rivals as alive), and decide whether the other victory checks run.
2. **No computer-player code inside.** Barbarians, the worker phase, threat routes and
   automated units must be gated, or the imagined game must have no barbarian player.
3. **Assumptions for world-wide facts.** Add fields for religions already founded, wonders
   already built and advances known somewhere, filled from the player's knowledge. Otherwise
   the player can found a religion or build a wonder that is already taken.
4. **Copy only what a person could see.** Remembered cities hold the full city record
   (production, stores, buildings), and diplomatic relations hold private fields. Read only
   what a person could see. Diplomacy needs a constructor that builds a public-only
   relation.
5. **An explicit struct literal for `Simulation`.** Keep the explicit literal, never
   `..Default::default()`, so that any new field added to `Simulation` fails to compile until
   someone decides how to fill it.
6. **Speed.** Most of the cost is the city happiness calculation and processing rival cities
   that do nothing. If the budget proves tight, skip processing for inert rivals' cities,
   cache happiness results within a turn, or both.
7. **Building from any agent player** needs Task 7's per-player sight. The trial had to switch
   the on-screen player on a copy.

## About the trial code

`crates/civcraft-sim/src/sim/imagined_trial.rs` on branch `ai-interface/task-3`; throwaway, not
for merge. All its tests are `#[ignore]`. Run them with:

`cargo test --release -p civcraft-sim imagined_trial -- --ignored --nocapture --test-threads=1`

fmt, clippy and the layering test pass. The full `scripts/check-rust.sh` test suite was not
run on this throwaway branch. The only change outside the new file is the `mod` line in
`sim.rs`, and the new tests are all ignored.
