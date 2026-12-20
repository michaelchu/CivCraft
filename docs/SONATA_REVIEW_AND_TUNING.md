# Sonata review and tuning recommendations

Reviewed 2026-12-13 at `3a915c29` (wave 8C), following the review of
`41ba068e`. This is a snapshot of the implementation and a proposal for
experiments. The [Sonata design](superpowers/specs/2026-12-12-sonata-ai-design.md)
records the approved behavior and the implementing team's gameplay results.

**Keep the current architecture. Fix observation and bookkeeping errors before
tuning the decisions that depend on them.** Sonata already separates strategy,
plans and tactics behind the seat API. The main obstacle to comparing variants
is that policy changes require a rebuild and several settings affect more than
one decision.

## What changed and what the results say

Since the earlier review, Sonata has gained campaign reinforcement, aircraft
missions, amphibious campaigns, government financing, paid peace offers,
civilian protection and a minimum science allocation when funds permit.

The design reports the following totals for the same 12 seeds. The success rate
is campaigns capturing a city divided by campaigns launched. Cities taken by
other means count toward the separate city total.

| Metric | Wave 7 | Wave 8 | Wave 8C |
|---|---:|---:|---:|
| Cities lost | 14 | 24 | 5 |
| Rival cities taken | 9 | 14 | 10 |
| Campaigns launched | 36 | 30 | 28 |
| Campaigns capturing a city | 7 | 13 | 8 |
| Campaign success rate | 19% | 43% | 29% |
| Final cities | 144 | 161 | 169 |

Wave 8C lost 19 fewer cities than wave 8 and finished with eight more.
Successful campaigns fell from 13 to eight. These totals justify looking at
survival and offensive performance separately. Several policies changed together,
so the totals cannot identify which change caused either result. The next
comparison should show per-seed outcomes and whether the gains persist on
unseen maps.

## Correctness findings and regression tests

These are code-review findings at the reviewed commit. The walls failure was
also reproduced in a temporary test at `41ba068e`. The relevant reconstruction
code was unchanged at `3a915c29`. The tests proposed below are follow-up work.

### 1. Opening losses can disappear from war memory — high priority

In [rivals.rs](../crates/civcraft-agents/src/sonata/rivals.rs#L338-L350),
`observe` increments `lost_in_war` for each lost city. When it later recognizes
[a new war](../crates/civcraft-agents/src/sonata/rivals.rs#L442-L448), it
resets that counter. If a rival declares war and captures a city between two
Sonata turns, the loss can disappear before the peace decision. This also
affects defensive posture after peace.

Initialize the war record before attributing losses. Test a declaration and a
capture between observations, then verify the counter is one after observation
and stays one on the next quiet turn. Include a second war to check that old
losses are cleared only once.

### 2. A settler can keep moving toward an abandoned site — high priority

Wave 8C [rechecks sites during war](../crates/civcraft-agents/src/sonata/tactics.rs#L68-L97).
Closing the plan leaves the unit's go-to order in the simulation. If no replacement
site is available, [shelter](../crates/civcraft-agents/src/sonata/tactics.rs#L131-L143)
returns for a busy unit. The engine then
[continues standing orders](../crates/civcraft-sim/src/sim/mobility/movement/orders.rs#L352-L388)
after agent planning.

Cancel the stale order, refresh the unit view and choose a replacement or
shelter. Test a settler already following a multi-turn route when war begins.
Make the destination unsafe with no alternative site. Check position and orders
after the engine processes standing orders, as well as after Sonata returns.

### 3. Production and research can budget the same trade — policy question

[Production](../crates/civcraft-agents/src/sonata/plans.rs#L66-L73) and
[spare gold](../crates/civcraft-agents/src/sonata/economy.rs#L222-L230)
can assume 60% tax under a government that allows it. With 20% luxury and a
40% science floor, only 40% remains for tax. The current affordability estimate
can therefore approve expenses that require science to fall later.

Decide whether new recurring upkeep should preserve the science floor whenever
feasible. If so, share one calculation across both callers that accounts for
luxury, government limits and legal 10-point increments. Test 0%, 20% and 40%
luxury, plus the existing low-treasury exception. If the extra spending is
intentional, record when the AI chooses that trade-off.

### 4. Imagined games lose observable state — high priority

[Imagined-game construction](../crates/civcraft-sim/src/sim/agent_api/imagined.rs#L504-L518)
recreates rival cities from their size and identity and rival units from their
kind, position and HP. Visible walls disappear. Veteran rank and fortification
also need parity checks against the seat's combat forecast.

Carry over only what the seat can observe. Test that a visible walled city
still has walls immediately after imagining, and compare forecasts for visible
units before any simulated action. Vary hidden buildings independently to
verify that private information stays hidden.

### 5. Own-turn diplomacy can miss attitude updates — high priority

[Sonata](../crates/civcraft-agents/src/sonata.rs#L95) reads diplomatic news
before proposing deals. [AgentBrain](../crates/civcraft-sim/src/sim/agent_api/brain.rs#L176)
clears the feed when the turn closes. A deal made or refused during that turn
can miss the [attitude update](../crates/civcraft-agents/src/sonata/rivals.rs#L301-L303)
even though the proposal counters change.

Retain newly generated events until the next observation or consume them once
before returning. Test both outcomes of a Sonata-initiated proposal across two
turns and a save/load boundary. Verify each event contributes exactly once.

### 6. Siege comparisons can misprice both choices

[The siege scorer](../crates/civcraft-agents/src/sonata/campaigns.rs#L3376-L3427)
counts a rival unit missing from the final visible set within two tiles as
destroyed. A surviving unit can leave the radius or disappear when sight is lost.
Credit confirmed losses only. Test one survivor leaving sight and one confirmed
loss separately.

The waiting option advances time but reuses the original list of present units.
Include eligible arrivals from the campaign roster and recompute participation
after advancing. Test a reinforcement that can reach the site next turn and
another that cannot.

### 7. The evaluation harness can give incomplete evidence

[Seat analytics](../crates/civcraft-headless/src/analytics/analyzers/seats.rs#L120)
counts agent reports but misses the separate trace-limit event. A late fault
can be dropped after 256 reports. Mark that run incomplete and test overflow
followed by a fault. The [harness](../scripts/check-sonata.sh) also leaves
founding, orderly campaign endings and undefended losses as informational rows.
Report these separately from checks that ran. For paired imagining runs, report
the aggregate against the design's 60% criterion, with ties and missing runs
explicit.

## How tunable is Sonata?

Manual tuning is already practical. Automated comparisons would benefit from
runtime profiles and recorded experiment settings. A source scan found 284
named constants in [constants.rs](../crates/civcraft-agents/src/sonata/constants.rs).
Of these, 244 were directly referenced in one Sonata module, 34 in two, four in
three, one in four and one in five. The scan excluded comments, imports, test
sections and the constants file itself. Direct references measure where edits
are likely to matter. They cannot show every downstream interaction.

| Setting | Current value | What to watch when changing it |
|---|---:|---|
| `REVIEW_TURNS` | 8 | Strategy cadence, plan expiry and how quickly wartime losses fade |
| `MIN_CITY_SPACING` | 3 | Settlement density and competition for worked tiles |
| `SITE_MIN_SCORE` | 40 | How long the AI stays in expansion posture |
| `B_FRESH_WATER`, `B_COAST` | 6, 4 | Site ranking and time spent traveling |
| `UNSEEN_MARGIN` | 1.3 | Land and naval commitments, reinforcement and waiting |
| `HOLD_DISTANCE` | 8 | Campaigns, naval targets, aircraft, homeland defense and war decisions |
| `DEAL_MARGIN` | 10% | Trade acceptance and willingness to pay for peace |
| `PEACE_HOLD_TURNS` | 20 | How soon a recently concluded war can restart |
| `SCIENCE_FLOOR` | 40% | Research progress and recurring spending through `BUILD_TAX_CAP` |
| `DEFICIT_COVER_TURNS` | 20 | How much treasury is needed to sustain research during a deficit |

Some important choices still live in individual functions, including
[production weights by posture](../crates/civcraft-agents/src/sonata/builds.rs#L38-L63)
and the [expansion search radius](../crates/civcraft-agents/src/sonata/strategy.rs#L40).
Split shared settings only when experiments show a need for independent
control. For example, expanding defensive coverage currently changes which
rivals count as neighbors.

## Proposed experiment workflow

1. **Preserve the baseline.** Start with 25–40 policy settings grouped by
   expansion, economy, diplomacy, defense and campaign planning. Keep memory
   capacities and serialization limits internal. Read gameplay facts from the
   rules where available. Track search budgets separately so extra computation
   does not get mistaken for better policy.
2. **Load a versioned profile per seat.** Validate ranges, legal increments and
   dependent values. Record the resolved profile, revision and seed in each
   report. Save enough information to restore the exact policy after loading.
   Require unchanged decisions for the default profile on deterministic replays.
3. **Run paired comparisons.** Hold map, seat, civilization, difficulty, rivals,
   turn horizon and planning budget fixed. Change one setting first. For example,
   compare science floors of 30%, 40% and 50% with the same deficit horizon.
   Record the derived tax cap so the result is interpreted as a combined policy.
4. **Measure both benefits and costs.** Compare survival, cities founded, taken
   and lost, campaign outcomes, technology progress, disorder, forced losses,
   score and runtime. Record when the changed rule actually fired. Flag incomplete
   traces and correctness regressions before comparing strength.
5. **Validate on fresh games.** Keep the current 12 seeds as development cases.
   Reserve unseen seeds, rotate starting seats and include different map types.
   Report paired wins, ties, losses and the distribution of changes. Check longer
   games for late effects. Use automated search only after the measurements are
   reliable.
6. **Build personalities from the same baseline.** Try expansionist, scientific,
   diplomatic or defensive preferences as small profile adjustments. Keep the
   ability to react to emergencies in every profile. Compare each against classic
   AI and other Sonata profiles before considering a default change.

## Verification scope

At `3a915c29`, the library suites run with
`cargo test --offline -p civcraft-agents -p civcraft-sim --lib` passed 73
agent tests and 1,750 simulation tests, with one simulation test ignored.
The gameplay totals and scenario results cited in the design were not independently
rerun for this review. This document changes no gameplay settings.

## Status (2026-12-13)

Findings 1 to 6 were confirmed against the code at `19f7e53` and fixed in
`7e2e397` (wave 12; the design's Owner decisions record the choices).

1. Fixed: the war clock runs before losses are counted
   (`a_city_lost_with_the_declaration_stays_counted`).
2. Fixed: an abandoned settler's go-to is cancelled
   (`sonata-settler-war` scenario, seeds 42, 7 and 99).
3. Fixed as a policy: new upkeep keeps the science floor unless the treasury
   carries the deficit (`economy::upkeep_room`;
   `new_upkeep_counts_on_the_tax_that_keeps_the_science_floor`,
   `new_upkeep_keeps_the_floor_unless_the_treasury_carries_it`,
   `the_rates_keep_the_floor_unless_the_treasury_is_too_low`).
4. Fixed: imagined games keep map-visible buildings, veteran rank and
   fortification (`a_visible_walled_city_keeps_its_walls_when_imagined`,
   `combat_forecasts_match_in_the_imagined_game_before_any_move`,
   `buildings_no_map_shows_stay_hidden_from_the_imagined_game`,
   `a_remembered_city_keeps_the_walls_last_seen`).
5. Fixed: own-turn news is read once on the next turn
   (`a_refused_proposal_of_its_own_turn_is_read_once_on_its_next`,
   `a_deal_made_on_its_own_turn_is_read_once_on_its_next`,
   `news_from_before_the_turn_is_cleared_and_news_from_it_kept`).
6. Fixed: confirmed losses only, and the wait branch re-forms the assault
   (`a_siege_credits_only_rival_losses_it_confirms`,
   `a_waiting_siege_assaults_with_the_units_in_place_after_the_turn`).

Finding 7 belongs to the harness work (wave 11).
