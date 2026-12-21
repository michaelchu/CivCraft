# Headless analytics and tracing

The headless runner advances the real simulation. Domain modules emit passive
observations; independent analyzers interpret them; the reporter streams evidence
and publishes a compact review summary. Analytics never receive mutable gameplay
state and never participate in gameplay decisions.

## Components

| Component | Location | Responsibility |
| --- | --- | --- |
| CLI and orchestration | `src/headless_sim.rs`, `src/lib.rs`, `crates/civcraft-headless/src/headless/` | Configuration, advancing turns, dispatch, checkpoints |
| Runtime collector and event envelope | `crates/civcraft-sim/src/sim/io/trace.rs` | Lazy capture, subscriptions, phase labels, sequence IDs, overflow accounting |
| Domain event payloads | `crates/civcraft-sim/src/sim/urban/cities/observations.rs`, `crates/civcraft-sim/src/sim/urban/settlement/observations.rs` | Typed, versioned facts about actual execution |
| Read-only adapters and typed snapshots | `crates/civcraft-sim/src/sim/io/observation.rs` | Expose observational state without JSON strings or mutation |
| Snapshot provider registry | `crates/civcraft-headless/src/analytics/providers.rs` | Capture requested domains once per observation boundary |
| Analyzer interface and registry | `crates/civcraft-headless/src/analytics.rs`, `crates/civcraft-headless/src/analytics/registry.rs` | Select independent modules and union their requirements |
| Analyzers | `crates/civcraft-headless/src/analytics/analyzers/` | State, thresholds, findings, metrics |
| Finding lifecycle | `crates/civcraft-headless/src/analytics/finding.rs` | Episodes, recovery, recurrence, evidence references |
| Output | `crates/civcraft-headless/src/headless/report.rs` | Stream JSONL and atomically replace summary checkpoints |
| Scenario inputs | `crates/civcraft-headless/src/headless/scenario.rs`, `crates/civcraft-scenarios/src/scenarios/` | Prepare registered scenarios or load persisted campaigns, then run traced actions |

There are two extension paths: events for transitions/decisions and providers
for persistent state. A new analyzer can use either or both. No runner or
reporter changes are needed to register an analyzer or provider.

## Agent seats

`--seat-agent SEAT=NAME` hands the civilization in that seat to a registered
agent; repeat it for more seats. Seats are numbered from 0 and NAME is an agent
the binary registers (`headless_sim` registers every agent in `AGENTS`, from
`crates/civcraft-agents`, including `scripted`, `sonata` and
[`sonata-director`](SONATA_DIRECTOR.md)). A scenario may seat agents of its own, and a flag for
the same seat wins. A loaded campaign keeps its agent seats. The report lists
the seated agents under `run.scenario.agents`, only when there are any.

Use `--agent-profile SEAT=PATH` to give an assigned Sonata seat a versioned
[tuning profile](SONATA_PROFILES.md). Each file applies to just one seat.
The report records file paths in `run.configuration.agent_profile_files` and
resolved policies, derived values and search budgets in
`run.scenario.agent_profiles`, keyed by seat number. The latter includes
Sonata seats using defaults or resuming from a save. A missing, unsupported
or invalid file fails the run before report creation.

`--no-imagine` stops every agent from playing imagined games
(`SeatView::imagine` returns nothing), for a generated game, a scenario or a
loaded campaign. Without it, each agent seat may advance 10 imagined turns,
build 32 imagined games and send them 10,000 commands per real turn. The
setting is not saved. The report records it as
`run.configuration.imagining: false` only when the flag is given.

```sh
cargo run --offline --release --bin headless_sim -- \
  --seed 42 --turns 100 --seat-agent 1=scripted --no-imagine \
  --report /tmp/scripted.json
```

An agent can report on its own play with `SeatTurn::trace(kind, detail)`. Each
report is an `agent.trace` event (payload `seat`, `kind`, `detail`) for the
seat's civilization; it returns nothing and changes nothing in the game. At
most 256 are kept per turn (then one `agent.trace_limit`), and the kind and
detail are clipped to 64 and 512 bytes.

Sonata reports two decisions as space-separated `key=value` pairs.

- `war_readiness` covers each peaceful rival whose desire exceeds the declaration
  threshold. Check `reason` for an existing front, a recent city loss, capacity,
  an empty reserve, no viable target or readiness. Only `war_declared` confirms a successful voluntary declaration.
  Match by seat, turn and rival. The preview uses a known target, deployable
  reserves and the campaign selector. ETA before war estimates land travel.
  Expected losses cover combat at the target and exclude losses on the march.
  After home defense assignments the chosen city must pass a second preview.
  A declaration should match a same-turn `campaign_launched` by seat, rival
  and city. `war_deferred` records a failed final check or recovery. A ready
  rival that loses to another candidate need not have a deferral event.
  `campaign_held` indicates defensive relief took priority over a new launch.
  Active campaigns can still receive reinforcements. This check governs direct
  voluntary declarations, not wars triggered by opponents or alliances.
- `resource_project` records accepted worker orders for the next missing road
  segment from the capital towards a revealed owned military input. A move
  or work order does not guarantee a completed road or lasting supply.
- `resource_bid` shows the proposed one-time gold price for a strategic import.
  Check `deal_proposed` and `deal_accepted` for `strategic_import` to measure
  the result. Only revealed spares available on the trade screen are queried.
- `force_balance` gives reserve assignments, campaign members and home guard
  entries before strategy review and after campaign and naval review, as
  before/after pairs. Emitted for changes, campaign demand or every ten turns
  starting at turn 1. Join to `posture`, `research_goal`, `war_readiness` and
  campaign events by seat and turn. Counts alone cannot explain reassignment.
- `investment_budget` reports the pre-production state, cash after research
  commitments, reserve target and refill rate. `net` includes current Wealth,
  `buildings` and `units` are the current projected maintenance charges.
  `floor` and `backed` exclude Wealth and refill costs, at normal budget tax
  and at most one higher legal tax step respectively. `bridge` is the
  per-turn draw available above reserves over the policy coverage period.
  `pending` is the maximum queue charge seen by any one city.
- `support_budget` joins the investment record by seat and turn.
  Receipts are current projected net plus both upkeep charges less Wealth.
  `free=-1` means unlimited support. `next` is the price of one more
  eligible unit now. `queued` counts all eligible units on order,
  `queued_cost` prices them together, and `after` prices one more beyond
  them. `queued_buildings` is the sum of the queued building charges.
  Research and the emergency purchase floor are separate indicators
  (the floor already includes research). Guard and campaigns count
  reservations and plans. Committed attack uses hundredths. War gives
  the current footing trigger (active war, earlier losses, or neither).
  Track the most recent unmet `city_threat` by seat in event order.
  Compare the forecast with the next `economy.upkeep_bill` for that seat,
  before deductions. Subtract treasury writeoffs from the bill for gold
  paid and count forced sales and unit losses separately.
- `offer_review` counts trade candidates, local exclusions, stale choices,
  submissions and executions. `deal_proposed` records individual results.
  For ordinary bilateral offers the `diplomacy.transition` reason separates
  recipient refusal from failed validation or valuation.
- `production_prompt` gives one answer per next-build request.
  `production_review` is the turn pass proposal for a reconsidered city.
  The `role` field names the selection branch before tactical overrides.
  For the optional defender branch, `reserve` is `unused` when the decision
  did not reach it, `cost` when a paid increment would exceed the normal
  budget, `covered` for an idle reinforcement due in time, or `funded`
  when the defender was selected. Required guards bypass this branch.
  A proposal may be superseded. These are not completion events. `pick`
  uses b or u plus native building or unit index. Match the IDs for Library,
  University and Wealth in investment_budget. The city figures deduct
  other queues. `funded=1` identifies a building using the extra budget.
  Remaining entries are legal unowned building IDs and utility per turn
  to complete, or the first failed check (rule, cash, value or time).
  These scores are hypothetical if a unit or mandatory defense took priority.
  The Palace and Wealth are outside normal scoring. Absent choices do not
  identify the missing prerequisite. A missing final `end` flags clipping.
  Join on seat and city to production.completed to measure Wealth streaks.
- `victory_plan` samples Sonata every eight turns from halfway onward.
  `goal` is Develop, Protect, Chase, Culture or Domination. `left` counts
  remaining turns. `score` compares our running score with the best living
  rival. `offensive` indicates whether a new voluntary war may be considered.
  The usual readiness checks still apply. A sample does not imply a change.
- `research_budget` records a successful adjustment after the ordinary rate
  decision and city management. `tech` is the active advance. `tax`, `eta`
  and `net` are before/after pairs for tax percentage, projected turns left
  and forecast net gold per turn. A zero initial ETA means no science output.
  `reserve` protects the larger of emergency cash, ten turns of current
  upkeep and a planned revolution. `commitment` is the projected deficit
  without Wealth over the shorter of the remaining research time and the
  profile’s deficit horizon. It is recalculated each turn. Repeated estimates
  cannot be added to estimate realized turn savings. The ordinary science
  floor applies to offensives. Defense and insolvency can still override it.
- `strategic_capacity` samples those ten-turn checkpoints before production.
  Resources give known/owned/owned with road or railroad, including remembered
  terrain. Roads alone do not prove access. The three `access` flags show
  revealed supplies at the capital including imports, in horses, iron and
  saltpeter order. Knight and Cavalry give the seat's own technology status
  (0/1) and number of cities offering that exact unit. Older reports inferred
  technology from the research menu, which could misclassify locked eras.
  Sonata uses the seat's science-screen path to count and cost required
  earlier-era advances when selecting goals and deciding whether to switch.
  Missing choices can reflect replacements, local disconnection or
  obsolescence. Rates give science/tax/luxury.
  Budget gives forecast science/net gold/unit upkeep at current rates and
  `science_plus10` repeats with ten tax points moved to science (`na` if
  illegal). This fixed-city projection makes no affordability assumption.
- `strike_choice` compares a successful production order with a legal
  alternative. Read `chosen` and `runner` as unit indices, `value` and
  `value2` as ratings, and `eta` and `eta2` as estimates. A missing runner
  has index -1. `legal` counts candidates.
- `campaign_production` sums city decisions during the main production pass
  when campaign demand exists. `wanted` and `siege_wanted` are empire requests
  before other queues. Land requests for a visible understrength campaign
  include `reinforcement plan` in `campaign_demand`. A batch may request
  attackers for half the capable cities rounded up, capped at ten. Available
  cities are considered in estimated build plus travel order. Distance is
  wrap-aware and does not predict transport waits or terrain costs.
  `spare` is the usual upkeep budget. `room` is additional campaign gold per
  turn before pending unit and building commitments. It uses the legal tax
  split at the wartime science floor and excludes Wealth. Excess cash can
  cover a deficit over the configured horizon, after protecting the largest
  of five turns of upkeep, rush cash plus the treasury floor, and a planned
  revolution. Active campaigns can temporarily ease the science floor by
  ten points, or twenty for a city loss or home guard shortage. Neither
  adjustment pushes it below 20 or raises a lower custom floor.
  Preserved orders count as `committed`. New choices use `attacker`, `siege`,
  `defense` (other land military), or `other`. For Wealth, the first applicable
  campaign blocker is `posture`, `threat`, `queued`, `unavailable` (no legal
  requested kind), `upkeep` (pending upkeep including the proposed unit
  exceeds `room`), or `no_shields`. The queue check now precedes affordability.
  `fallback` flags unexplained Wealth. Zero counts are omitted. A menu alone
  cannot establish a missing technology or resource. Later defensive switches
  and production prompts can change the resulting queues.

The opt-in `seats` analyzer (`--analytics ...,seats`) publishes one record per
civilization under `analytics.metrics["seats.civilizations"]`: forced upkeep
losses (`economy.upkeep_shortfall` building sales and unit disbands) and
treasury write-offs, the longest run of turn ends any of its cities spent in
disorder, turn ends with cities and no current research, each city's size when
it has been held 60 turns (`aged_cities`, with `land_limited` for a city whose
land cannot feed it; `growth_cities`, `growth_size_total` and
`growth_average_size` count only the others), cities lost, the agent's `agent.trace`
reports counted by kind, and final score, cities and advances. It also counts
`agent.trace_limit` events (`trace_limit_turns`: reports were dropped, so the
evidence is incomplete) and reads three report kinds an agent may make
(Sonata does, from `sonata/audit.rs`): `expansion` at each strategy review
gives `expansion` (Expand reviews, after an Expand review, with a city able
to build a Settler at both, no Settler alive or in production and no city
founded since the earlier one, `stalled_reviews`); the campaign
launch, end, `campaign_losses` and `campaign_released` reports give
`campaigns` (captured, withdrawn, destroyed, `destroyed_piecemeal`, running,
`dangling`, `unmatched_ends`); and `city_threat` reports give each city lost
(`city_losses`, `cities_lost_seen`, `cities_lost_undefended`). The analyzer's
header documents the fields. Version 3 keeps the founding check unchanged
and adds `stalled_review_turns` and `stalled_on_wonders` to `expansion`.
These distinguish short review intervals from long ones and identify reviews
where wonders occupy every eligible producer.

Version 5 retains `defended` as an attempt anywhere in the warning period.
For the last warning before a loss, `last_warning` gives the turn,
`defenders_present` counts capable land defenders there, and `timely_relief`
counts assigned defenders whose known route from next turn beats the attacker.
Neither count includes transported units. `production_in_time` estimates whether
a defender or walls can finish first at current shield output. These estimates
assume the enemy can move before the next friendly turn. They cannot predict
future orders, combat or changes to output. Missing or stale evidence is null.
`cities_lost_without_timely_response` counts confirmed zeros across all three
measures. The comparison report lists missing evidence separately under
`losses_readiness_unknown`.

Sonata appends these diagnostic pairs to `city_threat` after movement.
Read the last warning **before** each ownership transfer in event order.
Use owner, city ID and turn to join production reviews and emergency
purchases, resetting the history on a transfer.

- `local_power` sums base defense × current HP of capable defenders.
  `ready_power` adds timely incoming units. Both exclude unfinished builds.
- Assigned incoming land units split into `timely`, `unfit` (cargo or
  unsuitable), `no_time` (enemy can act first), `blocked` (no known route)
  and `late` (ETA at or beyond attack). `eta` is the shortest measured route
  from next turn, or -1 if none measured. `committed` counts campaign
  assignments across the seat.
- `build_eta` counts city processing steps for a defender or walls including
  one for a filled box. `rush_gold` is the current gold quote for that order,
  before checking `cash` or reserve policy. Unavailable estimates are -1.
- `pressure` is the planner's weighted threat sum in hundredths. `adjacent`
  counts visible adjacent wartime land attackers. `guns` counts visible
  wartime bombard units in geometric range. These counts require a known
  war relation and do not predict orders or movement. A missing final
  `end 1` on an extended record signals clipping.

Version 4 adds `science` to each seat. The analyzer counts each observed
accounting turn once while the seat is alive with cities, regardless of how
often the report writes snapshots. `observed_turns` gives the denominator,
`total` sums actual output and `zero_turns` counts observations with zero
output. `longest_zero_streak` counts consecutive accounting turns with no
science. `longest_zero_start` is the first accounting turn of the earliest
such longest streak, or null if none occurred. A gap breaks a streak.
The existing `research_stalled_turns` check still counts turn ends without
a selected technology. A seat can have a target and produce no science.

`scripts/check-sonata.sh` judges an agent by the checks of the Sonata design
(`docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, "Evaluation"): it
runs the agent's `<agent>-` scenarios at seeds 42, 7 and 99 and a matrix of
full games with the agent in one seat, prints one table of checks per game and
exits non-zero on any failure. With `--profile PATH` it assigns the policy to
Sonata's primary scenario seat and to the chosen seat in generated games.
Use [the comparison runner](SONATA_PROFILES.md#compare-profiles) for paired
changes, rotated seats and all-Classic controls. Growth is judged against the classic seats in
the same game: the agent's average city size at age 60 must be at least 90% of
theirs. Any `agent.trace` kind starting `fault_` (for
example `fault_plan_expired`, `fault_unassigned_unit`) fails the game, and so
does a turn past the report limit. Rows the script cannot judge for an agent
are listed under "not judged", apart from the checks. With `--imagine-pair` it
plays every game again with `--no-imagine` and prints, per seed and in total,
whether imagining met the design's 60% criterion, with ties and missing runs
counted. Its
header lists the options and the report field behind each check.

```sh
scripts/check-sonata.sh --agent scripted --seeds 42,7 --turns 30
```

## Sonata strategic outcomes

Use Python 3.11 or later with completed six-seat games from the native rules.
Each batch root contains `original/<seed>/report.json` for Sonata seats 0, 2, 4
and `reverse/<seed>/report.json` for seats 1, 3, 5. Keep the event and snapshot
files beside the reports. Include cities, civilizations and research in the
snapshots, starting at turn 1 with a ten-turn checkpoint interval.

```sh
python3 scripts/sonata/test-strategy-outcomes.py
python3 scripts/sonata/strategy-outcomes.py "$BEFORE" "$AFTER" > outcomes.csv
```

Check matching configurations and opening snapshots separately. The script
checks assignments, seed sets, completion, trace limits and technology replay.
Capacity observations are seat samples by period (before turn 200, turns
200–400 inclusive, after 400). Compare the reported technology to advances
replayed through that exact event. An unavailable unit can have several causes.
A zero sample count means the trace was absent.

For turns 200–400, follow Sonata conquests from Classic and campaign launches
against Classic through game end. Retention requires uninterrupted ownership
by the conquering seat through turn of capture plus 10, 20 or 40. Divide held
by eligible to exclude truncated follow-up. Arrival is first observed siege
transition. Compare actual and ETA sums over the siege count only. Some
campaigns end without this transition. Combat shields use nominal rules costs
for completed units with attack, defense or bombardment. They exclude upkeep
and rush prices. Score and economic snapshots sum all starting Sonata seats.

Assault production compares legal options using attack, defense up to attack
and movement beyond the first point with weights 8, 2 and 3. Discount by build
and travel turns using the campaign ETA scale. Distance uses wrapped tile
distance and full movement per turn. Roads, terrain and interception can
change actual arrival. Research compares intrinsic capability without a
specific workshop. Combat odds and support limits remain separate.

## Scenario inputs

The runner accepts either `--scenario NAME` or `--load-campaign PATH`. Use
`--list-scenarios` to inspect registered names. Both forms produce a normal
`Simulation` and enter the same snapshot, analyzer, event, and reporting
loop. The runner attaches tracing before scripted actions and enables all
civilizations as AI before advancing turns. They are
mutually exclusive; omitting both retains generated-campaign behavior.

Without `--turns`, a scenario whose checks are written for a fixed window
runs that many turns (for example `harbor-trade-route` runs one turn and
`culture-wide-vs-tall` forty); the others run the general default of 30. The
definition sets this with `Scenario::new(...).turns(n)`, and an explicit
`--turns` still overrides it. The report records the turn count actually
requested under `run.configuration.requested_turns`.

At game over, `run.game_result.kind` gives the victory condition and
`run.game_result.winner` gives the winning seat, or null if there was no
winner. `run.game_over` retains the message for readers. A run stopped
before the game ended has a null `game_result`. A lead in score can coexist
with a rival's cultural or space victory.

Run the whole registered suite with `scripts/run-scenarios.sh [OUT_DIR]`. It
builds release `headless_sim` once (lean build with the `scenarios` feature),
runs every scenario from `--list-scenarios` except the `generated-ai`
generator at its intended length, prints a pass/fail table and exits non-zero
if any scenario fails. `SEED` (default 42) and `JOBS` (default: CPU count)
override the seed and the parallelism; reports and logs stay in `OUT_DIR`
(default: a new temporary directory).

Named scenarios are versioned Rust definitions. Their checks are written
under `run.scenario` and failed checks make the process exit unsuccessfully
after publishing the final report. Saved campaigns preserve elaborate starting
states without persisting trace buffers or analyzer state. The report records
their source path as provenance.

See [campaign save compatibility](SAVE_COMPATIBILITY.md) for supported
versions and migration defaults. All-computer campaigns resume live movement
orders. Interactive campaigns clear them. For deterministic continuation,
use a checkpoint from the same build. The oldest supported layout lacks
worker task records, which can change later decisions.
Resuming starts fresh analytics, so compare final campaign bytes
for a replay check and use uninterrupted runs for whole-game metrics.

The lifecycle is `prepare -> attach tracing/start analyzers -> execute actions
-> capture scenario_actions boundary -> simulate turns -> finish checks`.
Scenario actions therefore emit ordinary retained events and produce a typed
snapshot before turn simulation begins. Generated campaigns and loaded saves
without scripted actions omit that extra boundary.

Typed fixture construction belongs in the domain modules under `crates/civcraft-sim/src/sim/fixtures/`.
Registered definitions and checks belong in `crates/civcraft-scenarios/src/scenarios/definitions`. Scenario
definitions compose setup, actions, and checks; desktop-only input/rendering
assertions belong in the visual review path without coupling the headless
runner to UI code.

### Registering a scenario

The catalog entry point is `crates/civcraft-scenarios/src/scenarios/catalog.rs`. It includes `generated-ai`
and the optional definitions registered in `crates/civcraft-scenarios/src/scenarios/definitions.rs`.
Direct definitions live in `crates/civcraft-scenarios/src/scenarios/definitions`. A scripted definition is
a function over a newly generated campaign that records named checks:

```rust
pub(super) const SCENARIO: Scenario = Scenario::new(
    "example-action",
    1, // Explicit report contract version; independent of execution form.
    ScenarioKind::Actions { control: Control::Human, execute },
);

fn execute(game: &mut Simulation, checks: &mut Checks) {
    // Prepare through WorldBuilder, execute an engine action, then record checks.
    checks.push(("example_outcome", passed, detail));
}
```

Registration makes it available as `--scenario example-action` with no runner
change. `Scenario::new(id, version, kind)` is the only constructor. The enum keeps
mutually exclusive execution forms separate, and versions are explicit per
registered definition. `Control::Human` preserves the human seat before actions;
`Control::AllAi` enables every seat first. Command scripts enable all-AI play after
actions complete. Scripted actions use the reference map generator for the
requested seed and report that map's effective settings. The
`generated-ai` scenario accepts generation options. Fixed scenarios and
loaded campaigns reject world setup flags. Saved campaigns report their
seed and dimensions and leave generator settings empty.

For a scenario that spans normal campaign turns, use `ScenarioKind::Runtime`
with `control`, `world` and `setup` fields. `RuntimeWorld::Custom` describes a
fixture-built world and omits generator metadata. `RuntimeWorld::Reference`
retains reference-map provenance, as used by the scripted diplomacy runtime.
The setup receives the generated map and returns a starting campaign and an
observer for that run. Use the shared world builder to construct fixtures and
keep the returned city and unit IDs in the observer. Setup runs before the
initial snapshot. The observer receives each completed turn and cannot mutate
the campaign. Its structured observations appear under
`run.scenario.observations`. At every normal stop, including early game over
or a short turn budget, the runner asks the observer to evaluate all required
outcomes. Only those assertions contribute to the scenario check totals.

A runtime with `Control::Human` keeps the human seat active while the other
civilizations run normally. Scenarios can request trace kinds needed for their
checks independently of the report's event filters.

`ScenarioRun` is the per-run lifecycle for actions, observations and final
checks. Scripted actions can request preparatory turns with `action_turns` and
inspect them in `complete_actions`; the runner executes those turns within the
action boundary. The runner uses it for both scripted and normal-turn scenarios.

The world builder takes an ordered list of `CivPreset` entries. Each entry
uses a stable catalog ID and optionally replaces the civilization's starting
technologies. `None` uses the catalog defaults, and `Some(&[])` starts with
no technologies. The order assigns active player slots starting at zero.
The blank sea map retains the caller's seed and topology. Set the calendar
before placing entities or setting treaty history, then call `finish()`
before handing the campaign to the runner.

```rust
let mut game = WorldBuilder::ocean_campaign(
    map,
    &[
        CivPreset { id: "england", technologies: Some(&[Tech::COMBUSTION]) },
        CivPreset { id: "germany", technologies: None },
    ],
);
let mut world = WorldBuilder::new(&mut game);
world.start_at(120, 1900);
world.grassland((10, 24));
let city = world.city(0, (10, 24), 3);
let ship = world.unit(1, UnitKind::Battleship, (10, 25));
world.diplomacy(0, 1, Pact::Peace, 42, [3000, 5000]);
world.finish();
```

The builder also supports `government(owner, government)` for an unlocked
starting government, `embassy(holder, host)` and
`shared_vision(giver, receiver)` for directional access between contacted
civilizations.

Run `--scenario campaign-state-presets --seed 42 --turns 2` to see the
presets in action. The check verifies the starting governments at setup and
tracks diplomatic access over two campaign turns. The report also shows later
government changes made by the AI.

Use `world.tile(position, TilePreset::new(terrain, base_terrain))` to lay out
a fixture map before placing cities and units. A tile preset can also specify a
resource, river, road, railroad, or military base. A railroad includes a road,
and the builder rebuilds reciprocal river edges when the map changes.
`world.city_improvement(city_id, building)` places a regular improvement that
satisfies the city's normal construction requirements.

Run `--scenario harbor-trade-route --seed 42 --turns 1` to check Civ III
domestic trade over Harbors (Conquests Civilopedia `GCON_Trade`): England's
two Harbor cities, with Astronomy to cross Sea, share the Wine on one port's
tile before and after a normal turn, while its coastal city without a Harbor
does not. Germany's identical ports, without Astronomy, stay apart.
The building catalog marks Harbor as infrastructure so the AI accounts for
its trade network role before deciding which improvements to sell.

Use `city_production` to set a legal current build, its stored shields, and
an ordered worklist. Future worklist items are checked when reached.
`city_workforce` sets worked tiles and specialist counts in scientist, taxman,
entertainer order. Set the city's territory before assigning its workers.
`load_cargo` uses the regular boarding rules for units on the same tile.
Set `unit_readiness` after boarding or changing rank and HP. It presets
remaining movement fragments, fuel, and activity state.
`economy` sets treasury and science, tax, and luxury rates under the current
government. `research` sets an available technology, accumulated bulbs, and
an optional reachable goal.

Run `--scenario campaign-readiness-presets --seed 42 --turns 1` to check a
defended city with a worklist, a loaded Carrier and fortified guard, a
treasury and tax split, and a project one bulb from completion. The first
normal turn completes the Worker, advances the Harbor from the worklist,
and discovers Alphabet.

The naval assault is defined in
`crates/civcraft-scenarios/src/scenarios/definitions/naval/ai_assault.rs`. Run it with
`--scenario naval-ai-assault --seed 42 --turns 30`. It starts with a blank sea
map and an established war, then watches the original Galleon and its troops.
The short run path is covered in the CLI integration tests. The registry unit
test checks scenario names and exercises the scripted cases.

The ship combat scenario in `crates/civcraft-scenarios/src/scenarios/definitions/naval/ship_combat.rs` uses the
same API. Run it with `--scenario naval-ship-combat --seed 42 --turns 1`.
An elite Submarine intercepts a damaged Battleship on open water. The
observer tracks both ships by ID and requires a combat kill credited to
the Submarine's civilization and survival of the original Submarine.

The reference checks use seed 42. `settlement-ferry` version 4 uses fixed Rome/Inca
slots, an isolated coastal home and a fertile overseas island. Run it with
`--scenario settlement-ferry --seed 42 --turns 80`. The AI selects and funds
production through normal turns; the observer checks `ferry_queued`,
`settler_sequenced` and `island_founded`. It tracks the home-built ferry and founder
by ID, requires that founder to reach the island, and matches its founding
removal to the new island city. Outcomes must occur within 80 completed turns;
a run that stops before completing the milestones publishes unmet checks and fails.
Setup runs before the initial snapshot, with no scripted action boundary or
mid-run fixture mutations. Generator metadata is omitted for this custom world.
Seeds 1 and 18, which exposed roster-dependent failures in the old script, now
use the same controlled roster and geometry. The normal-turn test also repeats
seed 42 to check deterministic observations.

`ai-paradrops` version 3 runs two normal turns with fixed Rome/Inca identities.
Run `--scenario ai-paradrops --seed 42 --turns 2`. Paratroopers must drop beside
an enemy city on the tile with a road and irrigation, which their nation has
never explored, while a guard stays at home. Islands isolate the choice. The
observer tracks exact unit IDs and latches the three required outcomes within
two turns. Setup precedes tracing; no actions or fixture edits run after it.

### City governor campaign comparison

`city-governor-campaign` founds two human cities on the generated map and
advances the campaign with no further player commands. The paired
`city-governor-control` starts with the same citizen assignments and releases
governor control before turn one. Use the same seed and turn budget for both.
The control measures what happens when existing assignments are left alone,
including the simulation's ordinary assignment reconciliation.

```sh
cargo build --offline --release --bin headless_sim
mkdir -p /tmp/civcraft-governor
for seed in 42 101 202 303 404; do
  case "$seed" in
    42|202|404) turns=85 ;;
    *) turns=35 ;;
  esac
  for scenario in city-governor-campaign city-governor-control; do
    target/release/headless_sim --scenario "$scenario" --seed "$seed" \
      --turns "$turns" --analytics none --trace-domains none \
      --report "/tmp/civcraft-governor/$scenario-$seed.json"
  done
done
```

To test recovery directly, run `city-governor-food-shock` and
`city-governor-food-shock-control` for one turn. Both start with the size-three
capital working tiles that have just lost their food yields. Replacement tiles
remain available. The governed arm must apply nonnegative food in the
first city turn, and the control must apply a deficit. This checks the
actual city result after reassignment.

To test unrest handling, run `city-governor-unrest-shock` and
`city-governor-unrest-shock-control` with the same seed for one turn. Both
start with a size-three human city working three grassland tiles (its two
Regent content citizens cannot hold three workers) and a size-one neighbour. The report records whether
the target city forecasts disorder before turn processing and whether any city
enters disorder after processing. The governed case must start with a disorder
risk and finish without disorder; the control must exhibit disorder. This
isolates citizen assignment's effect on city mood, without changing empire tax
rates or adding military police.

The governed run fails its intervention check if a city never activates,
hands control back, has a food deficit or disorder, starves, or is destroyed
by famine. A failed check still writes a report. Check coverage and city
retention before comparing outcomes. Use each report's final
`run.scenario.observations[-1].state.totals` for accumulated counts. Growth
events record food applied during city processing. Each surviving city's
disorder flag comes from the disorder update in that phase. Output forecasts
describe the assignments at the end of each turn and list food, shields,
trade, gold, luxury, and science in that order. The reports distinguish those
forecasts from the food actually applied.

This comparison measures unattended citizen assignment during the opening
campaign. Production queues, military moves, empire policy, and a human
player's possible interventions are outside the experiment.

## Add a game trace

Define a serializable payload in the owning domain. Give it a stable namespaced
kind and increment its payload version for incompatible changes:

```rust
#[derive(serde::Serialize)]
struct UpkeepCharged {
    gold_before: i32,
    gold_after: i32,
    upkeep: i32,
}
impl crate::sim::trace::Payload for UpkeepCharged {
    const KIND: &'static str = "economy.upkeep_charged";
    const VERSION: u16 = 1;
}
```

Emit at the point where the result is known, using values the game already
computed. Both closures are lazy; disabled, unsubscribed, or full collectors do
not construct their arguments:

```rust
self.trace.emit(
    self.turn,
    || vec![trace::Entity::Civilization(owner)],
    || UpkeepCharged { gold_before, gold_after, upkeep },
);
```

Do not recompute a decision, draw random numbers, or change gameplay for tracing.
Report the reason actually used by a decision; do not infer one afterward.
Include all relevant participants so entity filters preserve interactions.
`emit_caused` accepts an optional prior event sequence when a direct causal link
is known. Existing initial hooks do not infer causal relationships.

The collector derives the source domain from the kind prefix. New domains do
not need registration in the collector. Prefix subscriptions (`economy.*`) and
analyzer subscriptions to exact kinds are supported. An event can be decoded
with `Event::decode::<PayloadType>()` when the payload also implements
`Deserialize`; the helper checks its kind and schema version.

Currently instrumented: actual city food/growth processing, production
completion, city founding, and settlement-site selection. Growth traces describe
observed behavior, not an expected Freeciv rules oracle.

## Government and diplomacy evidence

The default analyzers now include `government` and `diplomacy`. Their independent
snapshot providers are `governments` and `diplomacy`; requesting either analyzer
retains its required snapshots even with `--snapshot-providers none`.

`governments` records each configured nation's name, current government, pending revolution,
alive/AI status, city count, candidate availability and scores, best available
choice, and the first turn with a review after a revolution. Only nations the
classic AI plays have scores; a barred government has none.

`government.decision` records a review (by chance, or on an advance that opens a
government) or the choice after anarchy: the state before it, the selected government and the outcome (`retained`,
`revolution_started` or `adopted`). `government.changed` separately records
revolution starts (including war-driven revolutions) and actual adoptions. The
government analyzer counts decisions and changes and flags selections that
differ from the best available choice. A nation often keeps a government that
scores lower until its next review.

`diplomacy` records sorted player pairs with names and alive flags, first contact, pacts and expiry turns,
directional attitude scores (lower is friendlier) and words, embassies, shared vision, pending offers, and war plans with
countdowns and reasons. Directional arrays follow `players` order. A null pact
means no contact, distinct from explicit War.
Regular civilizations intentionally start first contact at Peace
(the owner-approved Civ III-style exception); barbarians remain at War.
Run `--scenario peaceful-first-contact --turns 1` to check peaceful contact,
a gift that improves attitude, explicit war declarations and barbarian hostility.

`diplomacy.transition` records contact, treaty changes and expiry, AI offer
proposals, treaty execution acceptance/rejection, explicit offer declines, war
plans, war decisions, deferrals, and declarations. It includes actor,
counterparty, reason, prior/current pact and applicable treaty terms, including
AI-to-AI interactions. Rejected execution identifies validation/valuation
failure; it does not provide a full breakdown of every rejected clause or every
candidate the AI considered. The diplomacy analyzer counts actions and reports
contacted pairs and active war plans; these describe activity, not diplomatic
optimality. `diplomacy.active_war_plans` counts the wars planned between living,
contacted players who are not at war (LAT-42).
Pact proposals still exclude the selected nonallied potential enemy, but an
ally is never excluded by that ranking. Economic trade scans peaceful partners
independently, with a persisted per-pair cooldown and a bounded candidate search.
`diplomacy.trade_decision` records candidate counts, rejection categories,
reserves and the selected offer's gains for both sides. The named metrics
`diplomacy.trade_decisions` and `diplomacy.recent_trade_decisions` summarize these
decisions. Lean mode suppresses identical repeated unsuccessful decisions;
verbose mode retains them all. Use `--scenario proactive-trade --turns 1` for
focused coverage. The policy is intentionally independent of Freeciv's AI;
parameters and trait interests are in `default_diplomacy()` in `crates/civcraft-rules/src/rules/policies.rs`.
Needs-based gold, map and recovery proposals emit
`diplomacy.negotiation_decision`; reason counts and the latest eight decisions
appear under `diplomacy.negotiation_decisions` and
`diplomacy.recent_negotiation_decisions`. Decisions include proposed terms,
the actor's reserve, funding shortfall and recovery values. A selected proposal
is an intention: follow its `offer_accepted`, `offer_rejected` or pending human
offer evidence to establish execution. Map values count previously unknown
transferable tiles, so repeated maps do not have recurring information value.
Aid is bounded by verified need, attitude, donor surplus and a per-offer cap.
All these proposals share the persisted pair cadence with technology trade.
Lean mode suppresses identical unsuccessful negotiation decisions independently
of technology decisions; verbose retains them all. Run the release
`diplomatic-aid` and `diplomatic-maps` scenarios with
`--seed 42 --turns 1`. Their fixtures precede the initial snapshot, and checks
match selected terms to actual accepted treaties during normal advisor turns.
Government and diplomacy event counts are run-local and marked
incomplete after collector overflow. Output filters do not filter analyzer input.

For a focused report:

```sh
cargo run --offline --release --bin headless_sim -- \
  --turns 80 --analytics government,diplomacy \
  --snapshot-providers governments,diplomacy --report /tmp/politics.json
```

Start inspection in `report.json`, before opening the raw streams:

- `findings` contains candidates for investigation and their evidence references.
- `analytics.metrics["government.nations"]` names the surviving nations and shows
  current/best available governments, research goals, pending revolutions, advice
  age and the snapshot turn to inspect for full candidate scores.
- `government.decision_outcomes` counts every collected decision, including those
  compacted out of event output. `government.recent_changes` shows the latest
  32 government changes with evidence references.
- `diplomacy.relationships` names contacted pairs and shows pacts, attitudes, pending
  offers and war plans. `diplomacy.recent_activity` shows the latest 32 actions
  with reasons and evidence references. These recent lists are bounded views;
  earlier retained events remain in the event sidecar.
- Event evidence includes `available:false` when output filters or limits omit
  its record. `coverage.events_compacted_by_kind` separately counts compaction;
  `coverage.events_not_retained` includes compaction, filters and output limits.

The default `--report-detail lean` mode applies across adapters. It writes
`changes.jsonl`: per-boundary records containing only changed entity
rows, with `provider`, stable `key`, `before`, and `after`. Null `before` means
creation; null `after` means removal. The first record establishes the lean
baseline. Rows are inspection projections, not complete state or a replay log:

| Provider | Lean inspection content |
| --- | --- |
| Cities | Population, ownership, production, disorder, specialists, growth status; omits routine food counters and worked-tile arrays |
| Civilizations | Identity, survival, city/unit counts; omits routine gold/score ticks |
| Units | Identity, owner, type, HP, orders/state, worker task; omits movement coordinates/budgets, route destination and work countdown |
| Research | Known technology, research target/goal, rates and discoveries/losses; omits progress/accounting ticks |
| Lifecycle | Changed cumulative totals and every boundary-local lifecycle fact |
| Governments | Adoption, revolution target, available governments, best choice and research goal; detailed score refreshes stay in retained decision events |
| Diplomacy | Contact, pact, offers, embassies/vision, and war-plan reason/status; omits countdown and attitude |
| Territory/custom providers | Changed full values; unknown fields are preserved |

Research and lifecycle boundary-local changes are always appended when nonempty,
even if consecutive batches match. Government/diplomacy snapshots omit unused
civilization slots, retain configured nations after elimination, and preserve IDs.

Lean mode persists full snapshots at the initial boundary, scenario actions,
checkpoints, finding evidence boundaries and the final boundary. The timeline
lists these retained boundaries. All analyzer inputs remain complete each turn.
This lets readers follow a finding to a full snapshot without keeping every
routine dump. The final report's research/lifecycle summaries retain full totals.

Lean event output suppresses identical successful government decisions until
advice/state changes, ordinary food-storage ticks that exactly match nonnegative surplus without
population change, and successful settlement-search diagnostic counters. It preserves
refreshes, anomalies, growth/starvation, failed searches, government changes,
production, settlement choices/founding, research, lifecycle and diplomacy events.
Compaction happens only when writing output; analyzers still receive every event.

Use `--report-detail verbose` to preserve every exact snapshot and selected event
(ordinary trace filters and limits still apply). Storage is lossless: verbose
snapshots use field/array deltas between full baselines, and large event payload
members share dictionary records. No per-turn values, decisions, entity details,
array order or interval history are discarded. The changes stream stays empty.
Profiling is a separate opt-in measurement of computation cost.

Expand evidence before using ordinary JSON tools:

```sh
cargo run --offline --bin report_read -- report.json --turn 80
cargo run --offline --bin report_read -- report.json --stream events --sequence 476
cargo run --offline --bin report_read -- report.json --stream snapshots > expanded.snapshots.jsonl
```

`report_read` supports raw lean/older JSONL and verbose encoded streams. Optional
`--turn`, `--phase` and event `--sequence` filters apply after reconstruction.
Missing baselines, sequence gaps, malformed edits or unresolved shared references
fail explicitly. The reader honors published record counts so unfinished tails
from a running simulation do not invalidate its last checkpoint. Keep the report
and its sidecars together; individual verbose
lines can depend on earlier records or the shared-values sidecar.

## Opt-in simulation profiling

With `--profile-turns true`, simulation code can create a scoped timing with a
stable module/operation name:

```rust
let profiler = self.trace.profiler();
let _scope = profiler.scope("ai.worker_planning");
self.plan_workers();
```

The cloned handle lets a scope stay alive while the simulation is mutably
borrowed. Scopes close automatically, including on early return, and may nest.
Profiles aggregate call count, inclusive time, and exclusive time by name for
each turn. Disabled profiling returns no scope and does not time the operation.
Prefer meaningful work units over one scope per tiny helper; pair timings with
existing or new `count_operation` workload counters when investigating scaling.
Nested inclusive timings overlap, so use exclusive time when comparing
contributions across scopes; do not sum inclusive timings.

Focused scopes include `worker.plan` and `worker.route_map`,
`offense.target_search`,
`city_manager.arrange`, and `city_manager.query`. The arrangement scope includes
lattice construction and nested search calls; compare its exclusive time with
the nested query time to separate setup from search. Worker routing records
expanded map nodes plus eligible and reachable worksite candidates, so those
counts show the remaining search work relative to the destinations the planner
can use. Use the existing worker route, offensive search, government
evaluation, and city-manager iteration counters alongside the new measurements.

AI ramp investigations also have `ai.units.*` branch timings and
`offense.candidate_route`. `movement.route_costs_to_many` measures shared
destination searches; the `movement.route_search_graph_multi_*` counters show
their calls and expanded nodes. Ground invasion planning records
`ai.invasion_support.batch_calls` and `ai.invasion_support.units_scanned` for
its per-attacker city-marker pass. In Freeciv's `ai/default/daiunit.c`,
`find_something_to_kill()` initializes invasion markers once per attacker and
uses one pathfinder map to score multiple cities. Keep that shape when adding
target scoring so a new city does not trigger another full route traversal.

Settlement profiling records `settlement.best_city_site`, nested under
`advisor.build.settlement` or `ai.units.transport`. Compare exclusive
times to avoid double-counting nested scopes. Per-turn counters report site
searches and generic route-search calls and expansions.
`movement.route_costs_to_many` reports a shared multi-destination traversal;
compare its map expansions with the number of pickup destinations queried.

## Add an analyzer

1. Create a module under `crates/civcraft-headless/src/analytics/analyzers/` and implement `Analyzer`.
2. Return a `Descriptor` containing a unique stable ID, analyzer version,
   event kinds, snapshot provider IDs, and effective thresholds.
3. Add its module declaration and factory entry in `registry.rs` (including
   `IDS`, used by `--list-analyzers`).

The `production` analyzer is an event-only example. It subscribes to
`production.completed`, keeps a counter, and publishes a metric. The `growth`
analyzer shows stateful comparisons across typed snapshots. The `settlement`
analyzer shows periodic checks using multiple providers. Its
`expansion_by_civilization` metric compares Settlers produced, cities founded,
active founder-capable units, selected sites, and searches that found a site.
`settlement.site_search_completed` reports whether an active Settler's search
found a site, and how many tiles it could walk to.

Callbacks:

- `on_start`: initialize against the snapshot before the first simulated turn.
- `on_event`: consume subscribed events in deterministic emission order.
- `on_boundary`: inspect an end-of-turn snapshot.
- `on_gap`: learn how many requested events the collector dropped in a batch.
- `finish`: publish final metrics without resolving unobserved conditions.

Analyzer IDs namespace metrics and finding keys. Use `AnalysisOutput::check`
for a heuristic candidate and `invariant` only for an established invariant.
Pass a stable per-condition/entity key. Explicit negative checks resolve an
existing episode; missing data or silence never resolves it. A later recurrence
opens a new finding ID. First/last observations do not prove continuity across
unobserved intervals. The current built-in checks remain heuristic candidates.

After an event gap, event-based negative checks cannot close findings during
that run; an explicit complete snapshot check can still establish recovery.
Event-dependent analyzers should handle `on_gap` to invalidate their own counters
or inference state. Global coverage metadata also marks event-derived results
as incomplete. Filtering output alone does not create a gap in analyzer input.

Thresholds for the initial modules are exposed through `--growth-stall-turns`
and `--settlement-check-every`. Add configuration for a new analyzer in the CLI
configuration/factory, while leaving the execution loop unchanged.

## Add a snapshot provider

Implement `SnapshotProvider` in the provider registry (or a module it registers).
Its read-only `capture(&Simulation, &mut Snapshot)` method inserts typed data
under the provider's stable ID. Register the provider and its selectable ID in
`providers.rs`; no central enum or snapshot schema edit is required. Use a
read-only domain adapter on `Simulation` if the needed state is private.

```rust
// In the provider:
snapshot.insert("economy", EconomySnapshot { /* observed values */ });

// In an analyzer declaring the "economy" provider:
let economy = snapshot.get::<EconomySnapshot>("economy");
```

Snapshot values must implement `Serialize + 'static`. Typed access uses a
checked downcast, not JSON parsing. Provider IDs must not collide with the
reserved envelope fields `turn`, `phase`, and `city_count`, or other providers.
The registry captures the union of analyzer requirements and requested output
providers once per boundary. Required data is retained even if omitted from
`--snapshot-providers`.

City `growth_status` describes the current forecast and size/production limits;
actual failure to accumulate food is assessed by the growth analyzer.

The initial boundaries are `initial` and `turn_end`. Events carry finer phase
labels (`end_activities`, `city_processing`, `world_events`, `unit_activities`,
`ai_planning`, `turn_end`) and are drained after the full turn. There are no
callbacks inside gameplay and no intermediate-phase state snapshots yet.
Events must carry any transient before/after values needed for analysis.

## Configuration and coverage

```sh
cargo run --offline --release --bin headless_sim -- \
  --seed 42 --turns 10 --report /tmp/review.json \
  --analytics growth,settlement,production \
  --trace-domains cities,production,settlement \
  --trace-entities city:1,civilization:0
```

- `--analytics none` disables analyzers; `--list-analyzers` lists registered IDs.
- `--report-detail lean|verbose` selects output detail across adapters. Lean is
  the default. It does not change analyzer input or gameplay.
- `--trace-domains all|none|DOMAIN,...` selects persisted event domains.
- `--trace-entities all|city:N,unit:N,civilization:N` retains an event if any
  listed participant matches. Filters apply to persisted events, not snapshots
  or analyzer inputs. Arbitrary domain names allow newly instrumented modules;
  an unmatched name produces no events from that domain.
- `--snapshot-providers cities,civilizations,units,lifecycle,research,governments,diplomacy,minimap` selects output providers
  (these eight are the default; `territory` is also available). The final minimap
  requires the default `desktop` feature; graphics-free builds omit it;
  `none` records just the envelope plus analyzer-required data.
- The `territory` provider records map dimensions, row-major tile ownership,
  and a land mask so unowned land can be distinguished from water. City
  snapshots include centers; settlement events record selected-site score,
  travel and nearest-city distances, radius overlap, first-worker tile, and
  actual founding distance to the nearest existing city.
- `--trace-buffer-events 10000` bounds requested events buffered per full turn.
  Overflow increments a counter and notifies analyzers. Payload sizes vary.
  Zero dropped events establishes collector coverage only; it does not prove
  every gameplay path emits an event. Diplomatic contact is initialized by
  physical contact or a contact-granting effect; visibility alone does not
  establish diplomatic contact.
- `--trace-max-events 50000` and `--trace-max-bytes 16777216` bound persisted
  events for the whole run; these limits do not stop analyzer dispatch.
- `--stop-on-finding none|any|invariant` optionally stops after a full turn.
  Defaults to `none`; built-in heuristics cannot trigger `invariant` mode.
- `--checkpoint-every 10` controls publication frequency.
- `--profile-turns timing` records lightweight total/phase wall-clock timings
  and starting city/unit counts, without named scopes or operation counters.
  Use this mode to observe turn-time growth. The default is `false` (off).
- `--profile-turns true` retains full detailed profiling for existing scripts.
  Add `--profile-prefixes worker,city_manager` to collect only matching
  scope and counter names (exact names and dot-separated descendants, not
  arbitrary string prefixes). Names are filtered independently: selecting
  `ai` does not include counters named `normal_paths`, for example. Unknown
  but syntactically valid prefixes collect nothing; inspect an unfiltered
  report for available names. Excluded scopes are rejected before locking.
- `--profile-start-turn N --profile-end-turn N` restrict detailed profiling to
  an inclusive **campaign turn** range, including when loading a save. Either
  bound may be omitted. Total/phase timings remain available on every turn.
  These filters require `--profile-turns true`; they do not filter analytics
  events or snapshots. Each profile's `details_recorded` identifies whether
  details were enabled for that turn. Empty details do not imply no work.
  With prefix filters, exclusive scope time subtracts only recorded child
  scopes; unrecorded child work remains attributed to the recorded parent.
- Leave profiling disabled for ordinary scenario checks and benchmark final
  speed with it disabled. Detailed scopes add measurable overhead; compare
  fixed turn windows with the same selection. Report configuration records
  `profile_mode`, `profile_prefixes`, and the selected campaign-turn bounds.

For example, observe timings cheaply, or inspect worker planning at turns 100–110:

```sh
cargo run --offline --release --bin headless_sim -- --seed 42 --turns 200 \
  --profile-turns timing --report /tmp/turn-timing.json
cargo run --offline --release --bin headless_sim -- --seed 42 --turns 110 \
  --profile-turns true --profile-prefixes worker \
  --profile-start-turn 100 --profile-end-turn 110 --report /tmp/worker-profile.json
```

Snapshots stream to disk rather than accumulating full history in memory. Their
size grows with requested turns and selected/required providers; event limits
do not limit snapshots. The compact timeline and findings remain in memory.
I/O errors fail the runner rather than silently continuing without evidence.

## Report schema 10

`report.json` is the review entry point:

- `run`: status, stop reason, effective configuration, elapsed execution time,
  commit SHA, dirty-tree indicator, turn count and game-over state.
  `configuration.map_generator` is `genesis` or `civ3`. `world_settings`
  contains the selected generator's inputs and is null for a loaded campaign.
- `analytics`: enabled analyzer versions, thresholds, observation boundaries,
  and namespaced metrics.
- `coverage`: required-event overflow, events not retained by filters/limits,
  and effective snapshot providers.
- `summary`, `findings`, `timeline`: compact review information.
- `turn_profiles`: present as an empty array unless profiling is enabled. Each
  entry contains total turn time, phase times, scoped timing aggregates
  (`spans`, with call count and inclusive/exclusive seconds), starting entity
  counts, and operation counts such as city-manager search iterations and
  advisor cache hits/misses. Timings are diagnostic wall-clock observations
  and do not participate in simulation decisions.
- `evidence`: relative filenames, record counts, and lookup guidance.

Each run reserves a directory beside the summary, such as `report.json.run-1/`.
Resolve each `evidence.*.path` relative to the summary's parent directory.
When moving a report, keep its run directory alongside it. The reader also
accepts older reports with adjacent files.

Reusing a report path leaves earlier evidence intact. The most recently
published checkpoint wins, even if multiple writers are running. Use separate
summary paths to retain both summaries. An interrupted run can leave an
unreferenced directory. Remove old run directories only when no writer, saved
summary or reader needs them. Regenerate historical split baselines once when
switching from the old flat layout.

The run directory contains these files.

- `changes.jsonl`: lean entity changes and interval history; see the
  inspection projections above. Empty in verbose mode.
- `snapshots.jsonl`: full snapshots at retained boundaries in lean
  mode. Verbose uses `jsonl_snapshot_delta_v1`: an initial/full baseline and exact
  deltas for every completed step. Full baselines occur at least every 64 records
  (or sooner when a full record is smaller). Use `report_read` for full JSONL.
  `cities`, `civilizations`, `units`, `lifecycle`, `research`, `governments`,
  and `diplomacy` are independent provider sections.
- `minimap.png`: one final minimap, written when the run stops.
  It shows terrain, current territory and city markers without fog of war, using
  the in-game terrain/civilization palette and staggered, horizontally wrapped
  projection. `evidence.minimap` links the PNG and records its turn, phase,
  map dimensions and civilization color legend. This is an asset-free simulation
  overview, not a screenshot of the desktop UI.
  The default `minimap` output selection is final-only: no map arrays are written
  to per-turn snapshots, no intermediate PNGs or HTML viewer are generated, and
  running checkpoints have `evidence.minimap:null`. Excluding `minimap` from
  `--snapshot-providers` disables the export; `none` does so too. Builds using
  `--no-default-features --features scenarios` retain research analytics but omit
  minimap support and keep `evidence.minimap:null`.
- `events.jsonl`: selected events, raw JSONL in lean mode or
  `jsonl_events_shared_v1` wrappers in verbose mode. Every selected verbose event
  has a record; sequence gaps can still arise from filtering or overflow.
- `shared.jsonl`: verbose event payload members of at least 128
  serialized bytes that are objects/arrays, stored once and referenced by ID.
  Empty in lean mode. The event byte limit includes both event and shared-value
  bytes; rejected/filtered events do not publish new dictionary entries.

Finding evidence references use `snapshot_turn` or `event_sequence`. Event
references omitted from disk are marked `available:false`. Snapshots referenced
by the built-in analyzers are always retained. Turn counters in phase events
can precede the following end-of-turn snapshot's counter.

All streams flush before a summary checkpoint is atomically published.
`running` means a checkpoint; `completed` means the runner reached its turn
limit, game over, or configured finding stop. A terminated run can leave its
last valid `running` checkpoint. No findings is not proof of correct gameplay.

Schema 10 adds lossless verbose encoding and `report_read`. Inspect each
stream's `evidence.*.format` before parsing; encoded lines are not standalone
snapshots/events. Schema 9 adds lean/verbose output, the inspection change stream,
sparse full snapshot retention, and separate compaction accounting. Schema 8 adds
lifecycle accounting and each live unit's `home_city`. Schema 6
replaces implicit sequential step timings with scoped timing
aggregates. Schema 5 replaced schema 4's history sidecar with independent
snapshots/events, added the initial snapshot and analyzer metadata, and
introduced finding episode IDs. Readers should inspect `version` before
applying schema-specific queries.

For ramp analysis, use one fixed seed and world configuration, then compare
the mean and median of turns 1–10 against turns 71–80, the worst individual
turn, and the phase/scope shares. Record the late/early ratio explicitly.
Operation counts help distinguish algorithmic growth from machine noise. Always
compare snapshot sidecars byte-for-byte when evaluating an optimization.

Run from turn zero when measuring the end-to-end ramp or checking that the
slowdown naturally recurs. For focused late-game profiling, load a saved
campaign from around turn 70 and profile the next ten turns. This skips setup,
but represents only that saved state's population, unit rosters, and AI
decisions. Prefer a naturally advanced save over a hand-built turn-80 scenario
when diagnosing the observed slowdown. Use a named scenario for a compact,
controlled workload that exercises one specific path.

### Research analytics

The default `research` provider records each civilization's sorted
`known_technology_ids`, `known_count`, `future_techs`, `current_technology_id`,
`goal_technology_id`, current `progress`/`cost`, and `science_rate_percent`.
Resolve technology IDs using the report's single `technology_catalog` (ID, name,
era and prerequisites). Names and prerequisites are not repeated in every snapshot.
Unset targets/goals have null IDs.
Barbarians and unused civilization slots are excluded from the civilization rows.

`science_output` records the last actual accounting phase: its turn and the
science it put into research. There is no technology upkeep (Civ III), so this is
the whole gross output. It is null before the first observed accounting phase. An
inactive civilization can retain an older output record; inspect its turn.

`changes` contains acquisitions and losses since the previous snapshot, with turn,
phase, technology ID, owner, source and other owner where applicable. Sources
include `research`, `trade` (including treaty gifts), `espionage`, `conquest`,
`village`, `free_advance`, `first_discovery_bonus`, `civil_war` and
`transfer_loss`. Test-fixture grants without a more specific source use `unspecified`.
A technology gained and lost within one turn retains both records. Future Tech
completions and losses count individually and also update `future_techs`.

Each civilization's `totals` records initial knowledge, cumulative acquisitions
and losses, and counts by source. The latest state, totals and last interval are
also under `summary.research`; read `research.changes` batches in the lean change
stream or verbose snapshots for earlier intervals.
History begins at `since_turn`, so starting or loaded technologies are baseline
knowledge, not new discoveries. Saves and speculative clones do not carry this
run-local history. Disabled analyzers, trace filters and event-buffer/output limits
do not truncate analyzer inputs or research history in the lean change stream
(or verbose snapshots). Direct uninstrumented knowledge edits are
marked `unobserved` and set `complete_since_start:false` rather than guessing a source.

```sh
jq '.summary.research.civilizations[] | {name, known_count, science_rate_percent, science_output, totals}' report.json
jq -c '.changes[] | select(.provider == "research.changes") | .events[]' "$(jq -r '.evidence.changes.path' report.json)"
```

Run `--scenario research-history --turns 1` to exercise actual research completion
and treaty transfer with three regression checks. Select
`--snapshot-providers research` for research-only data, or exclude `research` to
omit it and the shared catalog. The final-only `minimap` export is independent.

### Unit and city lifecycle history

The default `lifecycle` provider adds cumulative `unit_totals` by owner and unit
kind, cumulative `city_totals` by owner, and `changes` since the previous snapshot.
The final totals and final interval also appear at `summary.lifecycle`. Read the
lean change stream (`provider:"lifecycle.changes"`) or verbose snapshot stream
for the full history; each interval is written once to avoid repeating an
ever-growing history in every snapshot.

Unit totals distinguish city production (`built`, a subset of `created`), live
units (`existing`), destruction, consumption (founding/joining a city or an
expendable action), disbanding, transfers, and upgrades. Change records identify
the unit, type, owner, location, turn and phase, with a reason or creation source.
Built units include the producing `origin.city_id`; `units[].home_city` is the
current support city and may differ. Transfers that replace a unit ID link the
previous ID. Upgrades and transfers do not count as new production or deaths.
A Great Leader created by an elite unit's victory has `origin.source` `great_leader`
and the winning unit's ID in `origin.winner_id`; it counts as `created`, not `built`.

City records identify the city ID, name, location, population and owner before
the action. Conquests record both owners; trade, propaganda and civil-war
transfers have separate reasons. Destruction records its reason and responsible
owner when known. A city captured and then destroyed between snapshots retains
both records, as does a unit built and lost within one interval.
A size-one city razed during conquest records destruction with reason `conquest`;
it does not count as an ownership transfer.

History starts at `since_turn`. Starting units and cities, including those in a
loaded campaign, count as `initial`; earlier production or losses cannot be
reconstructed from a save. Cloning or saving a campaign does not carry its
run-local history. Event filters, disabled analyzers and event-buffer/output
limits do not truncate lifecycle snapshots. Unexpected uninstrumented roster
changes are explicitly marked `unobserved`, counted separately, and set
`complete_since_start:false` rather than inventing causes.

```sh
jq '.summary.lifecycle.unit_totals, .summary.lifecycle.city_totals' report.json
cargo run --offline --bin report_read -- report.json --stream snapshots | \
  jq -c '.lifecycle.changes[] | select(.event == "city_transferred" or .event == "city_destroyed")'
```

Run `--scenario lifecycle-history --turns 1` for a regression exercising actual
production, same-interval loss, founding, disbanding, conquest, trade and city
destruction.

Run `--scenario culture-borders --turns 1` to verify accumulated city culture
claims a tile after crossing a border tier. Run
`--scenario culture-wonder-capture --turns 1` to check audited Palace and Sistine
Chapel rates, 1,000-year doubling, capture output, and original-builder
recapture. Run `--scenario culture-empire-victory --turns 1` to exercise the
map-scaled culture target and two-to-one lead through normal turn processing,
with culture distributed below the legendary-city threshold.

### Seed-42 80-turn ramp baseline

The deterministic tiny-map workload below is the current ramp regression:

```sh
cargo run --offline --release --bin headless_sim -- \
  --seed 42 --map-size tiny \
  --turns 80 --checkpoint-every 10 --profile-turns true \
  --report /tmp/civcraft-ramp80.json
```

Every profiled run prints a span and operation table to stderr and stores the
same totals as `profile_summary` in the report. To compare two profiled reports
span by span and operation by operation (reads `turn_profiles`, so it also works
on older reports):

```sh
cargo run --offline --release -p civcraft-tools --bin profile_diff -- \
  /tmp/civcraft-ramp80-before.json /tmp/civcraft-ramp80-after.json 25
```

Summarize one run, or emit an array of summaries for directly comparable runs:

```sh
cargo run --offline --release -p civcraft-tools --bin ramp_report -- \
  /tmp/civcraft-ramp80-before.json /tmp/civcraft-ramp80-after.json
```

The tool uses the first and last ten recorded profiles and reports their mean
and median time, mean entity counts, the late/early mean ratio, worst turn,
and early/late phase, per-operation span timing/call, and operation means. Keep
the workload and host fixed when comparing wall-clock values. Operation counts
are the preferred evidence that an optimization changed scaling rather than
host noise.

On the profiling host used for the November 2026 optimization pass, the final
run averaged 0.674 seconds for turns 1–10 and 7.468 seconds for turns 71–80,
an 11.08x late/early ratio. The worst turn was 11.35 seconds. Host timing is
noisy; operation counts and byte-identical snapshot sidecars are the stronger
comparison evidence. The aspirational ratio remains 3x or less and has not
been reached.

The remaining growth is distributed rather than attributable to one fixed
overhead:

- Offensive research still performs destination-specific path searches per
  advised city. Target searches grew from 2.1 to 15.5 per turn and candidate
  routes from zero to 79; these searches cannot be combined naively because
  movement class, boarding, hostile endpoints, and city origin affect costs.
- AI unit planning scales with the live unit roster and includes defense,
  reinforcement, invasion, and per-unit movement searches.
- Worker planning constructs a route map per eligible real or virtual worker
  and values activities across owned city radii. Activity-tile lookups are
  indexed, but route construction and tile valuation remain per worker.
- Government reevaluation periodically runs bounded city-manager searches for
  each candidate government. This produces the remaining five-turn spikes;
  staggering evaluations would change AI decisions and is not a transparent
  optimization.
- City production, domestic technology advice, wonders, and emergency worker
  assignment scale at least linearly with city count. Some contain nested
  building, technology, or city-manager candidate loops.

Do not share destination-specific path maps or retain advisor results across
turns without proving their invalidation rules. Production choices, unit
positions, diplomacy, visibility, transport state, technology, and city
assignments can all change the result. Prefer operation-count reductions with
exact snapshot parity over improvements visible only in one wall-clock run.

### Freeciv-guided ramp pass

The pinned Freeciv source at commit `3efab1385e` supplies the architecture for
the next pass. In particular, `ai/default/daicity.c` schedules slow-changing
building and founder wants over five to nine turns, while continuing to
evaluate volatile military and worker advice every turn;
`server/advisors/infracache.c` computes city-tile improvement values once per
worker phase; `common/aicore/citymap.c` uses flat map-indexed phase storage;
and the `pf_map_move_costs_iterate` users in `ai/default/daiunit.c` stop lazy
path expansion when the remaining movement-cost horizon cannot win.

CivCraft now follows those shapes without introducing a global path cache:

- stable building and settlement advice is persisted per city, scheduled over
  deterministic five-to-nine-turn intervals, and invalidated by production
  completion, capture, technology changes, and government changes;
- worker tile/activity values and safety checks are shared within a phase,
  while route cost, reservations, work rate, and road-network bonuses remain
  worker-specific; worker activity occupancy uses map-indexed vectors;
- production advice shares infrastructure values and compatible terrain
  projections across the owner's virtual workers, following
  `daicity.c:dai_manage_cities`'s single `initialize_infrastructure_cache`
  before the city loop. This cache is local to `prepare_ai_city_defenses`;
  isolated advice starts fresh, and nothing survives into spending, movement,
  city processing, or the next pass. Routes and arrival times are still
  calculated separately for each virtual worker;
- worker planning skips units without the worker flag, matching `daisettler.c`'s
  `UTYF_WORKERS` guard. Road-to-rail eligibility shares the phase's terrain
  projection cache. Road-network bonuses are reused only while the actual
  road/rail worker activity maps remain unchanged, and founding a city clears
  these caches along with other terrain projections. This preserves
  `infracache.c`'s requirement that newly assigned road work affect bonuses;
- government evaluation scans owner and home-city unit facts once per refresh;
- a transport's search covers its whole sea once for each order it weighs. Cross-actor reuse remains deliberately unsupported
  because movement, visibility, diplomacy, transport, risk, and zone of
  control are part of path compatibility.

The stable-advice schedule deliberately adopts Freeciv's less-opportunistic
five-to-nine-turn behavior, so its scenario snapshots can differ from the old
every-turn advisor. The schedule is saved to preserve deterministic reloads.
Military emergencies are not cached.

On the same quiet November 2026 host, clean release runs at commits `66663d0`
and `114ba0a` measured:

| metric | before | after | change |
| --- | ---: | ---: | ---: |
| turns 1-10 mean | 0.647 s | 0.667 s | +3.1% |
| turns 71-80 mean | 7.519 s | 6.608 s | -12.1% |
| late/early ratio | 11.62x | 9.90x | -14.8% |
| worst turn | 12.18 s | 11.71 s | -3.9% |

The pass materially reduced the ramp but did not reach the aspirational 3x
ratio. The remaining late window is led by domestic and military technology
advice, government projection, worker routing, and per-unit AI planning. Use
`ramp_report` and the new advisor, worker, government, and path operation
counters for subsequent comparisons.

## Test entry points

Both executables are thin wrappers around the library. Shared simulation,
analytics, UI, and CLI tests run once in the library harness:

```sh
cargo test --offline -p civcraft-headless -p civcraft-sim --lib -- analytics:: headless:: sim::trace::
cargo test --offline --workspace --no-fail-fast -- --test-threads=4
```

The binaries have `test = false`; select `--lib` rather than `--bin headless_sim`
for focused simulator tests. The headless invocation and report schema are
unchanged.

## Verification requirements

- Compare tracing on/off using the same seed, inputs, and observation providers;
  require identical serialized campaign and gameplay RNG state.
- Verify trace state is absent from saves and resets on load and cloning.
- Test detector thresholds, explicit recovery, recurrence, and missing data.
- Test subscriptions, entity filters, lazy disabled capture, overflow, and
  output caps; distinguish analytical gaps from evidence omissions.
- Verify summary references resolve to flushed evidence or are marked unavailable.
- Exercise a registered event-only analyzer and a custom typed provider to
  ensure the runner and snapshot envelope need no domain-specific changes.


### Shared AI strategic priorities

Civilization snapshots include `strategy` for living AI nations (null for human
or defeated nations). Weights for economy, science and military are relative to
100, not budget percentages. `posture` is `develop`, `recover`, `defend`, `prepare`
or `space_race`; crisis, war count, preparation and space-program flags expose
the reasons. `projected_income` and `gold_reserve` are retained in full snapshots
but omitted from lean changes to avoid routine financial noise. Strategy is a
read-only current-state assessment, not a persisted commitment or a prediction
of victory. Trait weights and pressure bonuses live in `default_strategy()` in `crates/civcraft-rules/src/rules/policies.rs`;
both research and trade use the technology interests in `default_diplomacy()` in `crates/civcraft-rules/src/rules/policies.rs`.

For example, list posture changes from a lean report:

```sh
jq -c '.turn as $turn | .changes[]
  | select(.provider == "civilizations" and .after.strategy != null)
  | select(.before.strategy.posture != .after.strategy.posture)
  | {turn: $turn, nation: .key, strategy: .after.strategy}' "$(jq -r '.evidence.changes.path' report.json)"
```

Run `--scenario shared-strategy --turns 1` in release mode for controlled
trade interest, wartime priority, reserve and recovery checks.


Run `--scenario trait-campaign --seed 42 --turns 20` for a paired runtime
comparison. The scenario clones the initial campaign and changes the subject's
civilization from Rome (Commercial/Militaristic) to Korea
(Commercial/Scientific). Starting assets, opponents, and RNG state are shared.
The report's `run.scenario.observations[].state` contains both campaigns' city
queues, production completions, rush purchases (gold or, under Despotism's
forced labor, population: each `production.rushed` payload carries `gold` and
`citizens`), research, accepted technology trades, and border-war objectives. The scenario checks that both campaigns
stay in step, complete production and accept a technology trade. Compare the
other outcomes, rush purchases included, in the observations.
Both campaigns are observed through the same turn, up to the requested turn
limit or an earlier game-over in the Rome campaign.
The report's general analytics and sidecars describe the Rome campaign.

### AI funding evidence

`economy.funding_decision` records the previous and chosen `[science, tax, luxury]`
rates of a computer nation, its gold and reserve, the lowest science share and the
luxury it aims for, and the income and science its new rates should bring (LAT-25).

These forecasts use current workers, specialists, building modifiers, mood and
unit upkeep. Later growth, production, citizen rearrangement, combat or discoveries
can change actual accounting. Research cannot fall into debt: there is no technology
upkeep (Civ III).

Lean compaction keeps changes in rates, science floor and luxury target;
verbose mode retains every collected decision and its financial inputs. Both
modes retain every `economy.upkeep_shortfall` event: `building_sale`,
`unit_upkeep_action`, or `treasury_writeoff`. These are important losses, not
ordinary voluntary sales/upgrades. Events identify the nation and the affected
city/building or unit where available. A `treasury_writeoff`
starts from the debt left by the bill; a sale or disband may follow it.
Include `economy` in trace domains when narrowing a run's coverage.

```sh
cargo run --offline --bin report_read -- report.json --stream events |
  jq -c 'select(.kind == "economy.funding_decision"
               or .kind == "economy.upkeep_shortfall")
         | {turn, phase, sequence, kind, payload}'
```

Use the `wartime-funding` release scenario for a controlled policy regression;
use verbose evidence for per-turn funding/crisis counts. Compacted lean events
cannot establish those frequencies without their omitted observations.

### Vassal diplomacy evidence

Diplomacy analyzer version 7 adds `vassalage` and `independence_reason` to
`analytics.metrics.diplomacy.relationships`. The agreement identifies its
subject, master, kind, start turn and original land total. Formation, eligibility
and dissolution use the existing `diplomacy.transition` event and appear in
`recent_activity` with evidence references. An eligibility event is not proof
of departure: inspect `vassalage_ended` and the next relationship snapshot.

## Military analytics

The `military` analyzer is registered in the default `--analytics` list and can
be selected on its own (`--analytics military --trace-domains military`). It
tracks passive `military.*` events together with `civilizations`, `diplomacy`,
and `lifecycle` snapshots without mutating gameplay state or adding cost when
disabled.

Events emitted under domain `military`:

- `military.combat`: battle participants, roles, elite/Army status, pre/post HP,
  power, city capture, Cruise Missile expenditure, and Great Leader eligibility,
  ineligibility reason, roll denominator, and created Leader ID.
- `military.leader`: Great Leader roll outcomes (`spawned`, `roll_missed`),
  rushed buildings (with shields saved and whether forming an Army was legal),
  Army formation (`formed_army`), Army member loading (`army_member_loaded`),
  the start of an Age of Science (`started_age_of_science`),
  and leader travel/sheltering.
- `military.bombard`: ranged and precision bombardments by artillery, ships,
  missiles, and aircraft (target kind, interceptions, HP damage, kills,
  buildings/population/terrain destroyed).
- `military.air_mission`: aircraft mission breakdown (`bombard`, `air_strike`,
  `air_superiority`, `rebase_bombard`, `rebase_strategic`, `refuel_wait`,
  `refuel_return`, `idle_on_base`), air-superiority interceptions and paratrooper
  drops.
- `military.nuclear_strike`: ICBM / Tactical Nuke launches, SDI interceptions,
  unit casualties, cities hit, and fallout tiles.
- `military.production_decision`: a computer city turns to another order
  (`selected`, `selected_role`, `at_war`).
- `military.turn_summary`: one summary per AI civilization per turn with
  unlocked military roles, fielded counts by role, per-unit dispatch branch
  counts, wartime idle military counts,
  and live Army status (loaded members, capacity,
  dispatch, movement).

Report metrics under `analytics.metrics`:

- `military.nations`: per-civilization scorecard covering unlocked vs built/fielded
  roles (`unlocked_but_never_used_in_war`), production stage wins and suppressions,
  unit-turn dispatch shares, combat efficiency and city softening, bombardment
  action counts split by `attacker_role` (`bombard.shots_by_role`),
  air/missile/nuclear totals, Great Leader eligibility/expected-vs-actual spawns,
  and Army utilization/combat.
- `military.wars`: per-war episode rollups (start/end turns, combats, total
  bombards and `bombards_by_role`, air/nuclear strikes, city captures, shield
  exchanges, Army engagements).
- `military.totals`: includes run-wide `bombards_by_role` alongside total bombards.
  The older per-nation `bombard.aircraft_shots` and
  `bombard.ground_naval_shots` fields remain for report compatibility; the latter
  counts every role other than bomber/fighter and is not strictly a ground/naval
  count. Prefer `bombard.shots_by_role` for unit-role analysis.
- `military.recent_combats`, `military.recent_strikes`,
  `military.recent_leader_events`: run-wide totals and bounded recent evidence.

Built-in heuristic findings (`heuristic_candidate`) flag `war_army_idle`,
`unlocked_role_unused_in_war`, `army_underutilized`,
and `leader_spawn_shortfall`. Lean mode compacts unchanged non-switching
production suppressions, peacetime turn summaries, and repeated idle/sheltered
aircraft or leader records while keeping all combat, strike, leader spawn/use,
and wartime summary events; analyzer metrics are identical in lean and verbose
modes.

```sh
jq '.analytics.metrics["military.nations"][] | {
  name, war_turns, unlocked_but_never_used_in_war,
  combat, bombard, air_and_missiles, leaders_and_armies
}' report.json

jq '.analytics.metrics["military.wars"]' report.json
```
