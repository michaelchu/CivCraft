# Tuning Sonata

Use a profile to change one seat's decisions without recompiling. Classic remains
the default controller. Selecting Sonata without a profile gives the built-in
policy. The [complete baseline](../data/agents/sonata/baseline.toml) lists every
setting at its default and a test checks that it matches the code.

Start with a decision test and check whether a single adjustment changes that
decision. Use a short replay to see its consequences. A single position cannot
establish a change in win rate. Before running hour-scale simulations, follow
the [owner's approval requirement](../AGENTS.md#choosing-the-right-test-path).

## Check one research decision

The fast test needs no campaign. Once compiled, it exercises the tax choice
directly, including the cases in which the seat should keep all available tax.

```sh
cargo test --offline -p civcraft-agents --lib flexible_science
```

With 60 gold, 20% luxury spending and a 40% science target, the test city
would lose four gold per turn at the target. The normal choice raises tax
to 80%, leaving science at zero. The optional policy can choose 70% tax
and 10% science. Losing one gold per turn would leave 40 after 20 turns.
The required reserve is 33, so 53 gold is enough for this choice and 52
is insufficient.

Use a save with Sonata already in the selected seat to check the next few
turns. The two profiles below use the same engine budget. Only the second
enables the intermediate rates.

```sh
cargo build --release --offline --no-default-features --features scenarios --bin headless_sim
python3 scripts/replay-sonata.py /path/to/zululand-318.save \
  data/agents/sonata/forecast.toml data/agents/sonata/science-recovery.toml --seat 1
```

The replay runs two policies in sequence and defaults to three turns each.
Both share **90 seconds** of wall time. A timeout stops the run and reports
an error. The runner prints the directory holding the logs and reports.
Check the fallback count, science actually produced, treasury, upkeep losses
and city losses together. A dash means no output observation for that turn.
The first accounting turn can still reflect the rates in the save. Compare
a new rate decision with the output for its accounting turn, which appears
in the following snapshot. The [Zululand replay results](SONATA_TUNING_RESULTS.md#wealth-and-research-on-turn-319)
show the observed science and treasury changes.

## Try one change

Run from the repository root. An experiment file can be as small as
[calm-garrison.toml](../data/agents/sonata/calm-garrison.toml).

```toml
version = 1
name = "calm-garrison"

[defense]
calm_exposed_garrison = 1
```

```sh
cargo build --offline --release --no-default-features --features scenarios --bin headless_sim
target/release/headless_sim --seed 42 --turns 8 --seat-agent 1=sonata \
  --agent-profile 1=data/agents/sonata/calm-garrison.toml \
  --analytics government,seats --report /tmp/calm.json \
  --save-campaign /tmp/calm.save
jq '.run.scenario.agent_profiles["1"]' /tmp/calm.json
target/release/headless_sim --load-campaign /tmp/calm.save --turns 3 \
  --analytics government,seats --report /tmp/calm-later.json
```

To put different preferences in the same game, assign both seats explicitly.
This is a useful interaction test. The paired runner below isolates the
effect of one policy by keeping its opponents fixed.

```sh
target/release/headless_sim --seed 42 --turns 8 \
  --seat-agent 0=sonata --agent-profile 0=data/agents/sonata/diplomatic.toml \
  --seat-agent 2=sonata --agent-profile 2=data/agents/sonata/defensive.toml \
  --analytics government,seats --report /tmp/two-policies.json
```

- Repeat `--agent-profile SEAT=PATH` for different seats. A profile requires an
  agent that supports it. A scenario or a loaded campaign can supply the agent.
  Only one profile per seat is allowed. File order on the command line is immaterial.
- Write UTF-8 TOML of at most 64 KiB. Version 1 requires `version = 1`.
  The optional name defaults to `custom` and must contain a nonblank character,
  fit in 64 bytes and contain no control characters. Unknown fields, duplicates,
  unsupported versions, nonfinite numbers and invalid combinations fail before play.
- A file overrides the built-in defaults for this build. The report records
  the full resolved policy under `run.scenario.agent_profiles`, plus the derived
  tax ceiling and fixed planning budgets. Paths supplied for this run appear in
  `run.configuration.agent_profile_files`. Use the settings to identify a policy.
  Two files may have the same name.
- Sonata saves the resolved settings in its seat's version 13 memory. Version 12
  has the same settings without the list of refused city sites. Versions 8
  and 9 use the baseline. Version 10 keeps its five original groups and uses
  the defaults for planning. Version 11 also keeps its four planning settings
  with flexible science off. A reload needs no profile file. Giving a new file on
  reload replaces that seat's policy with defaults plus that file, keeping its
  existing plans and observations. Use fresh games for whole-game comparisons.
  `--no-imagine` is a run-wide override and must be repeated after loading.
  See [campaign compatibility](HEADLESS_ANALYTICS.md#scenario-inputs) for the
  limits on reproducing games saved by earlier builds.

## Test the planning changes

Start with one of the sparse files in [data/agents/sonata](../data/agents/sonata).
Every setting in this group is opt-in. These switches change how Sonata makes
decisions. The underlying game rules, Classic and the built-in policy stay fixed.

The `[planning]` table adds five settings. `forecast` accepts `"legacy"`
(default), `"rounded"` or `"engine"`. `corruption_weight` ranges from 0
(the original estimates) to 1 (the full estimate). `government_budget`,
`timely_relief` and `flexible_science` default to `false`. This example tests
half of the estimated corruption penalty and keeps the tax and defence
settings at their default values.

```toml
version = 1
name = "half-corruption"

[planning]
corruption_weight = 0.5
```

| File | What it tests |
|---|---|
| [rounded.toml](../data/agents/sonata/rounded.toml) | Use the engine's per-city remainders for the rate choice and the treasury prediction saved for next turn. Keep the old tax bonuses, learned correction and build budget. |
| [forecast.toml](../data/agents/sonata/forecast.toml) | Ask the game for the current seat's budget at each candidate rate. Use it for rates, the treasury guard, reserves and new upkeep. |
| [science-recovery.toml](../data/agents/sonata/science-recovery.toml) | Start from the engine forecast. Test affordable intermediate rates when the normal decision misses the planned science share. |
| [corruption.toml](../data/agents/sonata/corruption.toml) | Deduct lost trade and shields when scoring prospective cities. Value a Courthouse by what it recovers on the current worked tiles. Discount starting a second government centre in the capital. |
| [government.toml](../data/agents/sonata/government.toml) | Try other governments if the first choice fails. Check the candidate's own rates, city mood and support costs. Share the remaining national support slots across queued purchases and optional military builds. |
| [relief.toml](../data/agents/sonata/relief.toml) | Keep defenders at potential donor cities, then use route times to send help to the earliest warnings first. Move reinforcements before other players can act. |
| [planning.toml](../data/agents/sonata/planning.toml) | Combine the full forecast, corruption weight 1, government budget and timely relief. |

The forecast holds the current workforce and production fixed. It includes
disorder, specialists, tax bonuses, building discounts, national unit support,
Wealth and ongoing gold deals. The full policy clears the learned correction
because the ledger now includes the expenses it used to estimate. It excludes
interest, growth, new builds, combat and one-off transfers. Long-lived
commitments cannot rely on the current Wealth build.

When `flexible_science` is enabled, Sonata makes its ordinary choice first
and assigns entertainers. A city in disorder produces neither science nor
tax, so relying on the earlier forecast can hide income from cities that
have just calmed down. Using the updated workforce and keeping luxury
fixed, Sonata tries legal ten-point steps between the ordinary choice and
the science floor. It compares the engine's rounded science output at each
split. A candidate must produce more science without increasing the number
of disordered cities. Ties favour more recurring gold. The policy leaves
the production budget unchanged and skips recovery while saving for a
revolution.

Normally the treasury must cover the deficit for `deficit_cover_turns`
(20 by default) while keeping 33 gold in reserve, excluding all Wealth
income. Wealth can fund a single turn of research if the projected net
including Wealth is at least zero and the treasury would still have 33
gold after that turn even if every city stopped producing Wealth.
Sonata checks the rates again on the next turn. For example, a deficit
of 95 covered by 95 Wealth requires at least 128 gold on hand.

With the engine forecast or the government budget enabled, a planned
revolution has a savings deadline. Sonata spreads the shortfall over the
turns left until its next strategy review, subject to its normal science
and reserve constraints. The separate rounding experiment keeps the
original ten-turn replenishment schedule.

The site estimate uses the centre and the best six known workable tiles,
evaluated at size six. It applies the game's rank, distance, size and rounding
rules to their potential trade and shields. The score keeps the original food,
resource, fresh water, overlap and distance terms. A Courthouse's upkeep still
enters the building budget once. The estimate holds other cities fixed and
does not predict which tiles a future workforce will actually use.

For a voluntary revolution, the government policy checks legal splits at
the planned science floor and increasing luxury shares up to the configured
cap. It requires a nonnegative recurring balance and no forecast disorder.
It keeps the commitment period, campaign and war safeguards, anarchy bill
and repayment test. In settled peace the score drops the blanket weariness
penalty. An immediate defence can still take priority over affordability.
While saving for a revolution, Sonata can change a new defender order with
at most one turn of shields invested. This applies only to an unthreatened
city with its full local garrison of stronger defenders already in place.

Timely relief checks current garrison orders and up to eight additional
candidates per threatened city. The map, roads and remaining movement come
from the seat's view. If every warned city is covered, other cities keep
their normal assignments. A late unit can still follow as backup. When an attack
is due on the enemy's next move, the response counts defenders already there.
The routine that retires older units can still upgrade local reserves, but
holds off disbanding them in a city under a war warning.
A warning or route estimate cannot guarantee the city will survive.

For a quick check of the comparison tool, use one start and a few turns.
Use the [saved position replay](#check-one-research-decision) for a late-game issue.

```sh
python3 scripts/compare-sonata.py --out /tmp/sonata-planning \
  --seeds 74001 --seats 1 --landforms pangaea --turns 8 \
  data/agents/sonata/planning.toml
```

## Compare profiles

The broader examples below can take hours. Get explicit approval for
the entire batch before using them for tuning.

```sh
# Grade the candidate alone, including the staged Sonata scenarios.
scripts/check-sonata.sh --profile data/agents/sonata/calm-garrison.toml --jobs 2

# Run three policies from each of the twelve tuning starts.
python3 scripts/compare-sonata.py --out /tmp/sonata-tuning --jobs 2 \
  data/agents/sonata/calm-garrison.toml data/agents/sonata/science-50.toml

# Change seats and map shapes. Include an all-Classic game for each fresh start.
python3 scripts/compare-sonata.py --out /tmp/sonata-validation --jobs 2 --classic \
  --seeds 74001,74002,74003,74004,74005,74006,74007,74008,74009,74010,74011,74012 \
  --seats 0,1,2,3 --landforms continents,pangaea,archipelago \
  data/agents/sonata/defer-wonders.toml
```

Both commands use [the same game checks](../scripts/sonata-game.jq) and require
`jq`. The first applies the profile to the primary scenario seat (1) and to
`--seat` in generated games. Its exit status includes **all** failed checks.
Use `--imagine-pair` to test disabling all imagining separately from setting
`campaign.siege_imagining = false`.

The Python 3 runner builds once in release mode, or takes `--binary PATH` for
an existing release build. It copies the executable, grading rules and input
profiles into a new output directory. The default is a temporary directory.
Arm 0 uses built-in Sonata unless you give `--baseline PATH`. Numbered candidates
follow in argument order. Each distinct seed gets one Tiny map, cycling seats
and landforms independently in the order given. The current default is Genesis
on a 30 × 60 grid. To compare with older results, rerun the control on the
same build. Seeds from the earlier 60 × 60 Fractal maps give different starts.
Each arm plays for 200 turns unless you give `--turns` or the game ends.
The other seats use Classic.
With `--classic` the runner plays one additional game per seed with Classic in
the test seat too. You can omit candidate files to compare only arm 0 to Classic.
After building the release binary above, `python3 scripts/test-compare-sonata.py`
checks the runner on short games and deliberately incomplete reports.

| Output | What to inspect |
|---|---|
| `manifest.json` | Binary and grading rule hashes, arguments, assigned cases, resolved policies and the exact settings that changed from arm 0 |
| `summary.csv` | One row per comparison with higher, tied and lower scores, range and median of the paired score changes, and totals of the other changes |
| `games.csv` | One row per game with rank, losses, research, economy, army composition, expansion, campaigns and failed checks |
| `pairs.csv` | Each candidate minus arm 0 for the same seed, plus checks newly failed or cleared. Only written when there are candidates |
| `classic.csv` and `vs-classic.csv` | With `--classic`, all-Classic outcomes and each Sonata arm minus Classic for the same seat and seed. Sonata-only fields stay blank |
| `SEED-SEAT-LANDFORM-ARM.json` and sidecars | Report, event log and snapshots for explaining a result |

The runner verifies the starting civilizations, units, research, diplomacy,
world settings and, between Sonata arms, planning budgets. A nonzero exit of
**1** means at least one newly failed check in a
matched game. **2** means a comparison could not be completed, for example
after a failed run, missing observations or a mismatched start. A baseline
failure shared by a candidate stays visible in `games.csv`. A zero exit
indicates no new check failures. Classic comparisons are descriptive and do
not affect this threshold. Inspect outcomes before recommending a change.

- A higher score at turn 200 is an interim lead. Rank is one plus the number of
  opponents with higher scores. A negative rank delta is better.
- To play to completion, use `--turns 540`. The game rows record `victory`
  (the condition that ended the game), `winner` (seat number) and `won`
  (whether the seat under test won). A blank means no winner was recorded.
  The summary compares `candidate_wins` and `reference_wins` only for
  `decided_pairs`, where both games have winners. Both policies can win on
  the same start. Both can also lose to another seat.
- `new_eliminations` counts starts where the reference survived and the
  candidate was eliminated. `avoided_eliminations` counts the reverse. Both
  can be positive when the total survival change is zero. The game checks
  measure specific behaviours. A seat can pass them and still be eliminated.
- `warned_losses` counts cities lost after a recent warning. For each, the
  runner uses the last `city_threat` report in the warning interval.
  `losses_below_need` counts those with fewer land military units present
  than requested. `losses_no_standing` counts those with none present.
  `losses_relying_on_arrivals` counts shortfalls that the units assigned
  from elsewhere would have covered. These counts overlap. Assignment
  does not establish arrival time, and the last report can precede combat.
  The four fields are blank for Classic. Compare with total losses to
  avoid overlooking attacks that had no warning.
- `warnings` counts city-turns under a wartime warning. `warnings_below_need`,
  `warnings_empty` and `warnings_relying_on_arrivals` apply the same tests to
  every warning, including cities that survived. `relief_sent` counts accepted
  early movement orders. `relief_arrived` counts the subset that reached the
  city immediately. `relief_refused` counts rejected orders. An individual unit
  can receive more than one order across turns. Classic has no agent reports
  for these measures. `courthouses` and `forbidden_palaces` count completions
  by the seat, excluding captured improvements.
- `first_settler` is the game turn the seat first finished building a Settler,
  excluding its starting unit. `second_founding` counts new cities founded,
  regardless of acquisitions or losses. These dates and `first_adoption` use
  the event turn, which can differ from the following snapshot's turn.
- Compare pooled growth using the sum of `growth_size_total` divided by the
  sum of `growth_cities`. `first_adoption` is the first recorded adoption after
  a revolution. A missing observation has a blank delta. Check how many seats
  actually changed government before comparing dates.
- `research_stalled_turns` counts missing research targets. Check
  `zero_science_turns` and `longest_zero_science_streak` to spot long stretches
  without output even when a technology is selected. `longest_zero_science_start`
  gives the first accounting turn of that streak. Compare `science_total`
  against `science_turns` to account for survival and different game lengths.
  Anarchy and temporary cash shortages can also cause zero output.
  Reports from before version 4 of the seats analyzer leave these fields blank.
- `other_units` excludes Workers and Settlers and can include noncombat units.
  `taken` counts recorded transfers to this seat. `captured` counts only formal
  campaigns that captured their target. Report ongoing campaigns separately.
- `city_bombards` and `other_bombards` count this seat's bombardment events
  with or without a target city, including actions outside a campaign.
  For a ground siege, match `siege_ids` on `campaign_launched` to unit IDs in
  the snapshots and `attacker_id` on `military.bombard`.
- `profile_garrison` counts turns when at least one minimum or front bonus
  changed before the shared garrison budget was applied.
  `profile_rates` compares the initial tax choice to the original tax calculation
  with the same luxury spending, current upkeep inputs and regular reserve
  schedule. It counts different choices, including when the chosen rate
  was already in effect. `profile_science` counts successful adjustments
  after assigning entertainers. Its trace gives original and adjusted tax,
  luxury, projected science, net gold and the contribution from Wealth.
  Later orders can change the actual output. `profile_launch` counts
  launches whose chosen force fell below the built-in margin. A policy can
  change the earlier buildup even if this count is zero.
  `profile_government` counts reviews with a sustainable target. Its event
  records the proposed rates, net gold and support. `profile_relief` counts
  turns with a dispatch attempt. Each event gives accepted orders, immediate
  arrivals and refused orders. The existing `city_threat` field `coming`
  includes all assigned units away from the city, even late backups.
- `deal_proposed`, `deal_accepted`, `peace_made`, `war_declared`,
  `war_declared_on_us`, `defence_short` and `defence_unaffordable` count
  the corresponding agent reports. Count offers and acceptances separately.
  A proposal may be refused or still open.
- Expansion traces give the original `able` count alongside `switchable` and
  `on_wonders`. The first measures population eligibility, the second applies
  the actual build-switch rules, and the third counts eligible producers
  committed to wonders. `stalled_review_turns` sums intervals ending in a
  flagged review. A two-turn interval and an eight-turn interval still each
  count as one failed review. `stalled_on_wonders` counts flagged reviews where
  every eligible city was building a wonder.
- Look at losses, eliminations, research stalls, late government adoption and
  failed scenarios even if aggregate score improved. Keep validation maps out
  of tuning. Repeat promising policies through the end of longer games before
  making any decision on the default controller.

## Compare responses from one checkpoint

A whole-game policy can change when a war starts. To compare responses to
the same threat, play a common opening, save it once, then load that file for
every policy. The turn-160 checkpoint on seed 71007 preceded the first
declaration of war against the baseline seat in the original Fractal run.
On a new map, choose the checkpoint from that game's event history.

```sh
out=$(mktemp -d)
sim=target/release/headless_sim
"$sim" --map-size tiny --landform continents --seed 71007 --turns 160 \
  --seat-agent 2=sonata --save-campaign "$out/opening.save" \
  --analytics government,seats --report "$out/opening.json"
for policy in baseline defensive lean-front calm-garrison; do
  "$sim" --load-campaign "$out/opening.save" --turns 40 \
    --agent-profile "2=data/agents/sonata/$policy.toml" \
    --analytics government,seats --report "$out/$policy.json"
  jq '[.run.scenario.agent_profiles["2"].settings.name,
       (.analytics.metrics["seats.civilizations"][] | select(.id == 2) |
       {cities, cities_lost, techs, score, forced_upkeep_losses})]' "$out/$policy.json"
done
```

All seats retain their state and plans. The loaded policies can change future
decisions. Scores and cities held reflect the whole game, while losses and
other analyzer counts cover only the last 40 turns. A resumed window can miss
the launch of an ongoing campaign or a city's original founding date. Use
the uninterrupted harness for those checks.

## Starting points for different play styles

The [sample files](../data/agents/sonata) are experiments. Pick one change
and check its effect on the relevant decisions before combining settings.
The profiles use the same rules for immediate dangers and legal moves.

| Preference | Example file | What to watch |
|---|---|---|
| Expansionist | `defer-wonders.toml` | First Settler, second founding, delays on wonders, long-run score |
| Scientific | `science-50.toml` | Technologies, actual rate changes, city losses, timing of revolution |
| Diplomatic | `diplomatic.toml` | Offers and acceptances, wars, peace, tech progress |
| Defensive | `defensive.toml` | Garrison changes on warned fronts, lost cities, upkeep and growth |

Use `--baseline` to check whether a second adjustment adds value. This example
compares an earlier limit on population spending to the same policy with
Great Wonders deferred. Each file resolves from the same built-in defaults.
The manifest's `changes` table should show just `expansion.wonder_min_cities`.

```sh
python3 scripts/compare-sonata.py --seeds 9,10,16 --jobs 2 \
  --baseline data/agents/sonata/early-growth.toml data/agents/sonata/growth-first.toml
```

## Version 1 settings

All bounds are inclusive. Use whole numbers for turn counts, city counts,
gold, shields and percentages. Fractional shares use 0 to 1 unless specified.
The [profile implementation](../crates/civcraft-agents/src/sonata/profile.rs)
defines types and validation. The [defaults](../crates/civcraft-agents/src/sonata/constants.rs)
also contain fixed search limits and safety bounds. Profiles cannot increase
imagining budgets, change rules or read hidden information.

| Section | Keys | Bounds and effect |
|---|---|---|
| expansion | `fresh_water_bonus`, `coast_bonus`, `resource_bonus` | 0–50 each, added to a site score |
| expansion | `overlap_penalty`, `distance_penalty` | 0–20 and 0–10 respectively, deducted for overlap and travel |
| expansion | `min_city_spacing`, `site_min_score` | 2–8 tiles and 0–300 points. Spacing respects the campaign minimum of 3. The expansion search reaches at least the requested spacing. |
| expansion | `cities_per_extra_settler` | 1–20 cities per additional Settler |
| expansion | `settler_leaves_from`, `citizen_rest_turns` | At 1–20 cities start leaving two citizens after a Settler and protecting young cities for 0–60 turns after a population payment |
| expansion | `settler_switch_loss` | 0–100 shields a switch to Settler may cost. Wonders and needed defenders remain protected |
| expansion | `wonder_min_cities` | 1–20 cities before starting a Great Wonder while expanding |
| economy | `science_floor`, `luxury_cap` | 0–100% in steps of 10, sum at most 100. The planned build tax ceiling is 100 minus the science floor. Government limits and solvency can force an exception |
| economy | `deficit_cover_turns` | 1–100 turns the treasury must cover a deficit |
| economy | `revolution_tax_room` | 0 to the science floor in steps of 10. Temporarily permit this many extra tax points while short of a wanted revolution's bill. The build tax ceiling stays fixed |
| economy | `gov_commit_turns`, `gov_min_gain` | 1–100 turns of commitment and 0–1 minimum relative gain |
| economy | `anarchy_bill_margin` | 0–500 extra gold reserved before a revolution |
| defense | `calm_exposed_garrison` | 1–5 minimum defenders for exposed cities without a hostile front or incoming attacker. The usual threat rules still apply |
| defense | `front_menaced_extra`, `front_warned_extra` | 0–4 extra defenders each, cumulative on a warned front. Only the precautionary front is budget-limited. The home guard can release the warned bonus while no attacker is in reach |
| defense | `upgrade_reserve_turns`, `walls_rush_keep` | 0–50 turns of upkeep to reserve and 0–500 extra gold to retain when rushing Walls |
| defense | `counter_min_odds` | 0–1 minimum counterattack probability |
| diplomacy | `deal_margin`, `min_proposal_gold` | 0–1 deal margin and 0–500 minimum proposal value in gold equivalents |
| diplomacy | `hostile_at`, `ally_trust` | −100 to 100 attitude thresholds, hostile strictly below ally |
| diplomacy | `ask_cooldown_turns`, `peace_hold_turns` | 1–100 turns between requests and 0–100 turns to respect a recent peace |
| campaign | `muster_wait` | 0–30 turns to wait for a force to assemble |
| campaign | `launch_margin` | 1–3 multiplier on estimated defenders for land and naval launch decisions, buildup, reinforcement and waiting |
| campaign | `abort_loss_share`, `hold_share` | 0–1 share of committed strength lost before aborting and 0–1 required strength relative to defenders |
| campaign | `strike_min_cities`, `strike_city_share`, `strike_max_build_turns` | 1–50 cities before buildup, 0.01–1 share of cities assigned to it, 1–100 turns per build |
| campaign | `siege_cost_share`, `siege_imagining` | 0–2 multiplier on siege shield cost in planning and a Boolean switch for siege imagining |
| planning | `forecast` | `legacy` (default), `rounded` or `engine` |
| planning | `flexible_science` | Boolean, default false. Try affordable intermediate rates below the science floor |
| planning | `corruption_weight` | 0–1, from original scoring to the full projected loss and Courthouse gain. Default 0 |
| planning | `government_budget` | Boolean, default false. Government feasibility and military affordability |
| planning | `timely_relief` | Boolean, default false. Prioritize actual arrival at cities facing a wartime warning |

## Extending the policy in Rust

1. Put the existing behaviour in `constants.rs` and declare the key, type,
   default and bounds in `profile.rs`. Check dependencies between keys in
   `Profile::validate`. Add the key to the complete baseline file and the
   table above. A sparse file needs no entry for an unchanged setting.
2. Follow the decision through planning, spending and execution. For example,
   `launch_margin` affects force assembly and reinforcement as well as the
   final launch. Derive linked limits in one place. Keep game rules, memory
   limits and planning budgets out of the configurable policy.
3. Preserve the previous binary layout when changing the fields saved in
   `memory.rs`. Version 12 stores a positional profile. Adding, reordering or
   changing a field requires a new memory version and an explicit reader for
   the previous one. Version the TOML separately if its meaning changes.
4. Test the boundary values and a decision where the new setting changes the
   outcome. Check a save and reload, compare the baseline with its previous
   event stream, and add a trace when existing observations cannot explain
   the difference.
