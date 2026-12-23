# Sonata Director

The headless runner has two Sonata controllers. Select one per seat. The existing
`sonata` keeps its original policy and saved id 2. The opt-in
`sonata-director` (id 3) coordinates the same tactical player through a
persistent national strategy. Classic remains the default for unassigned
computer seats.

On the desktop, `cargo play --ai sonata` starts new games in which this Director
plays every computer nation. Those games save, autosave and load normally, and a
loaded save keeps its AI, so the flag is not needed (or accepted) with `--load`.
Sonata sends a person offers, peace and trades alike. They wait as your turn opens,
behind the usual audience question, and lapse when its next turn comes. It stands by
an offer while it waits. As with every leader (DIP-06), it then says nothing for 32
turns, whatever the answer. A nation that has lost cities to you may add gold to
its peace offer.

## Try a short game

Run from the repository root. Reports and dashboards go into a fresh directory.

```sh
OUT="$(mktemp -d)"
cargo --offline run --release --bin headless_sim -- \
  --map-size small --seed 44 --turns 80 --analytics none --report-detail lean \
  --seat-agent 0=sonata-director --seat-agent 1=sonata \
  --seat-agent 2=sonata-director --seat-agent 3=sonata \
  --seat-agent 4=sonata-director --seat-agent 5=sonata \
  --report "$OUT/game.json"
python3 scripts/sonata/director-dashboard.py "$OUT/game.json" --out "$OUT/decisions.html"
printf '%s\n' "$OUT/decisions.html"
```

Open the HTML locally. The generator reads the report and its adjacent events
stream. The output is self-contained with no external assets. It accepts several
reports before `--out` and refuses to overwrite a file. The dashboard shows one
seat at a time, but the file contains the selected reports' Director traces
for every seat. Use it for post-game review. Avoid sharing an active game's
private plans with its players.

The timeline pairs the strategy review with production, research, battles
and conquests recorded for the same seat on that game turn. A completed
build may have been ordered many turns earlier. The signature action button
finds the next completion or combat event involving that unit. To open a
particular review, append `#seed=44&seat=4&turn=21` to the page address.
If several reports contain the same seat and seed, the first match opens.

Both seats accept [Sonata profiles](SONATA_PROFILES.md). The controller name
selects the architecture. Neither the default profile nor the optional
`wartime` flag selects it. A profile remains a separate experiment. Leave seat
flags off when resuming a save to keep its assignments. Replacing a controller
resets that seat's private memory.

## What a turn does

1. **Observe.** Read own cities, legal build menus, supplies, visible units,
   remembered cities, treaties, known contacts and public standings. Use
   Conquests RACE traits, starting advances, aggression, governor build
   preferences and favorite and shunned governments from the existing catalog.
   The source-backed values live in
   `crates/civcraft-rules/src/rules/civilizations.rs`. Their strategic effects
   are Sonata policy estimates. No rules, bonuses or difficulty settings change.
2. **Forecast.** Check the next three turns of cash exposure. Price operating
   reserves and recurring support at the science floor. Exclude Wealth and
   positive net foreign income from permanent commitments. Preserve current
   research and revolution commitments. Sample city, population, troop and
   science trends every eight turns. Compare research routes up to four
   advances, five for selected high-impact unlocks, using estimated time to
   completion and reducing distant benefits beyond 40 turns. Discount
   long-term investment as the final 100 turns run out.
3. **Prioritize.** Score nine simultaneous objectives from 0 to 100. A small
   change in projected returns can preserve a recently selected focus for
   12 turns. An immediate crisis takes precedence. Government preferences
   break close calls among viable options. Affordability, anarchy repayment,
   troop availability, terrain and enabled victory conditions remain binding.
4. **Allocate.** Relative food, shields, trade, local risk, coast and resources
   determine ten possible city roles. Limited settler and military workshops
   compete on what other production the empire would forgo. Committed builds
   consume capacity before adding orders. Workers compare useful improvements
   and connection projects. A high unit score never makes an illegal build
   available or releases a required guard.
5. **Act and remember.** Field command considers hybrid attackers and defenders,
   mobility, delivered force, siege, amphibious attacks and escorts. It tracks
   up to four threatened regions and the three most recent failed operations.
   Repeated sightings increase local readiness. They cannot establish another
   player's intent. The diplomacy layer remembers breaches and reassesses
   alliance or inherited-war commitments. Operations still require a specific
   reachable target. No observations transfer between games.

The role of a trait depends on opportunity. Seafaring can direct a coastal city
toward exploration or maritime production. It creates no naval priority without
a port. Scientific growth competes with defense. A balanced signature unit can
serve more than one role, but lack of resources, obsolete equipment, slow
training or a more capable rival option can close that window. A first Golden
Age can raise its value. It never authorizes a declaration on its own.

Once every unit of a siege is in place, the Director attacks when the capture
is at least 75% likely (`COMMITTED_CAPTURE_ODDS`), even if it expects to lose
more shields than it destroys. It holds off only for units still marching.
Original Sonata keeps its stricter exchange test. See
[the measurements](#siege-commitment-2026-12-22).

## Overseas strategy

The Director builds its chart from the seat's remembered tiles. Two stretches
of coastline may appear separate until a scout finds a land connection. A
known water route must respect the ships' safe depths, diagonal passages and
occupied tiles. Meeting a new rival or losing a port can change the plan.

- **Settling an island.** Compare a known, habitable shore with sites closer
  to existing cities. Food, spacing, the cost of a hull, travel time and
  visible threats matter. A port and a nearby supplier can share the work.
  Reserve one expedition at a time, with a real transport, a founder and a
  spare defender. The guard lands first. Check the site again before founding.
  If another nation claims it, try one alternative while both passengers
  are aboard. Otherwise look for a safe port or a beach with a walk home.
  If the ship is already within reach of a warship, a return step inside
  the danger zone must increase its distance from each ship that can still
  attack the new position.
- **Exploring.** Every civilization can scout by sea. A lack of contacts,
  Seafaring or Expansionist traits can justify a second scout once there
  are three cities. Seek separate frontiers, use available hulls first and
  revisit the research and trade value of sailing advances when safe depth
  blocks further discovery. A crisis takes precedence over that detour.
- **Preparing an expedition.** A particular rival city can justify ordering
  missing transports or an escort during peace. A ship under construction
  cannot carry soldiers. Readiness checks consider the hulls that can reach
  the port and make the crossing, their cargo limits and escort arrival.
  An old report about the target calls for a fresh look before committing.
- **Supporting a landing.** A second convoy can bring spare troops to a live
  siege or a newly captured port. Check the home garrison, crossing and
  objective again before departure. Preserve extraction capacity. A returning
  fleet with separated transports keeps responsibility for passengers even
  after its usual return window closes.
- **Reinforcing a friendly island.** One ferry can carry up to two existing
  reserves to a friendly port serving an attack, a peacetime assembly point
  or an urgent defense. Check local production, the time to collect troops,
  ship capacity, escort needs and the deadline before sailing. Recheck the
  objective and passage while under way. Recall the passengers if the port
  is lost. Once ashore they return to the regular land planner.
- **Protecting the coast.** Track up to three local threats to ports and
  convoys. Available warships can intercept, bombard, screen a landing or
  withdraw to repair. A new escort competes for production against other
  uses of the port. A sighting of an enemy transport says nothing certain
  about its cargo.

### Orders and upkeep

For a ground attack, count available forces and production on the known
landmass of the staging city. For a naval attack use the embarkation port.
Connected land is an estimate. Movement still needs a legal path. An order
records the full shortfall separately from the current production batch.
Other workshops' queues, completed units since review and actual ferry
passengers reduce duplicate orders. Only troops present count toward a
launch. Cities considering Wealth use the same limits on strike production.
If the shortfall stops improving for the build window plus one review
interval, suspend the target and reconsider the strategy.

Discretionary recruits must fit recurring revenue after existing queues,
reserve replenishment and funded research. Allow for one more science step
when it would shorten the current advance. Campaigns, colonization and
emergencies keep their own checks. The first wartime transport for soldiers
waiting in port can use campaign funds when regular income falls short.
Dual-purpose troops can defend until
committed elsewhere. In peacetime the Director may retire an obsolete
reserve when it saves paid support and stronger defenders remain in place.

Try the [registered naval scenarios](SCENARIOS.md) before a long campaign.
For an island start in the example above, use `--seed 47 --landform archipelago
--ocean-coverage 80`. For a comparison between two revisions of Director,
keep each revision frozen and reverse the same seats on the same map. The
ordinary `sonata` seat is a separate policy.

## Interpreting traces

The recorded scores are policy priorities. They are neither proportions of the
treasury nor measured probabilities of a game victory.

| Trace | Interpretation |
|---|---|
| `director` | Leading and supporting priorities, crisis and recovery, fronts, cash, operating reserve, recurring room before orders, goal context and signature-unit window. The reason highlights one condition. |
| `director_evidence`, `civilization_strategy` | Catalog identity, two starting advances, preferences, traits and signature readiness. Aggression maps the catalog range −2…2 to 1…5. |
| `research_route` | Held, best and selected objectives. Each entry gives the advance, estimated path length in turns or beakers, and relative value per cost. The target can include prerequisites. |
| `city_roles`, `production_review`, `production_prompt` | Counts of city roles, individual choices, specialty, local constraints and ongoing commitments. A review is not a completion. |
| `muster`, `muster_stalled` | Target, staging point, available workshops, requested batch, gap, queued and completed troops, passengers, last improvement and suspension. Paired counts give attackers then siege units. |
| `ferry_order`, `ferry_plan`, `ferry_dispatch`, `ferry_delivered`, `ferry_recall` | A proposed transport, reserved crossing, boarding, verified unloading or return order. Count dispatched and delivered troops separately. |
| `city_roles.troop_room`, `support_saved` | Allowance for extra recurring troop costs and the immediate gold per turn released by a successful retirement. |
| `director_trade` | Candidate count before final screening and partners with a viable offer. Withheld options are filtered before submission. |
| `regional_command`, `coastal_watch` | Threats, staffed reserves, recent setbacks and coastal orders. |
| `sea_exploration` | Ship position after a scouting move and its intended frontier. Count distinct seats or destinations separately from orders. |
| `colony_plan`, `colony_wait`, `colony_stage` | Selected port, supplier, valuation, missing crew and actual progress. A plan can expire before boarding. |
| `colony_divert`, `colony_cancel`, `colony_founded` | Alternative shore, reason for stopping, or the actual new city and the party that founded it. Use city lifecycle events to measure survival. |
| `expedition_prepare`, `expedition_recon` | A specific shortfall or a ship moving to verify a rival city. Neither establishes a declaration or landing. |
| `expedition_supply`, `expedition_dispatch`, `expedition_reinforced`, `expedition_recall` | Follow-up request, departure, delivered troops or recall. The delivery flag `siege` distinguishes live battles from occupation. |
| `war_readiness`, `operation_forecast` | Target and ready force, travel estimate, unique units, estimated combat success and casualties. A favorable assault can still fail to arrive. |
| `victory_plan` | Race estimate, public rival pressure and progress. Scores, conquest, domination, city and empire culture, space and diplomatic routes depend on enabled conditions. A vote forecast uses known relations. A Sonata voter still supports itself when eligible and otherwise abstains. |

The Director uses `agent_api` and the regular command checks. Version 17
stores strategy (up to 640 bytes), maritime plans including the ferry
(832 bytes), an optional muster (40 bytes) and the optional wartime block
within the existing 64 KiB seat allowance. Version 16 saves retain their
fleets, with no initial ferry or muster. Version 15 preserves strategy and
starts with empty maritime notes. Rebuild the chart from seat knowledge each turn.
Original Sonata continues to write versions 13 or 14 and read earlier layouts.
The Director works with imagining disabled. The existing per-turn imagination
limits also apply when it is enabled.

## Check a change

```sh
cargo --offline test -p civcraft-agents --lib
cargo --offline test -p civcraft-sim --lib agent_api
cargo --offline test -p civcraft-agents --test sonata director_and_original
python3 scripts/sonata/test-director-dashboard.py
```

For a comparison, reverse the two controller assignments on the same map
while preserving the other settings and compare the same civilization in the
same seat. Keep game outcomes and behavior separate. Check feature use only
where a civilization had an opportunity. A closed resource window, unmet
neighbors or a landlocked start changes the appropriate response. Follow
the workload guidance in [AGENTS.md](../AGENTS.md#choosing-the-right-test-path).

### Siege commitment (2026-12-22)

In 16 complete games, 59 of the Director's 166 campaigns expired. Many of those
forces stood beside a city they were nearly certain to take. The launch test
asked only whether the force could take the city. The siege also required a
profitable exchange of units, and the imagined comparison then preferred one
more turn of waiting on every turn.

The table pairs the Director with and without the fix on 32 starts: 540 turns,
tiny maps, Classic in the other seats. Seeds 82001–82016 are the games used to
find the fault. Seeds 83001–83016 are fresh.

| Change per game | 82001–82016 | 83001–83016 |
|---|---:|---:|
| Captures | +2.9 (from 2.4) | +0.6 (from 2.0) |
| Expired campaigns | −3.1 (from 3.7) | −1.0 (from 1.5) |
| Score, with standard error | +67 ± 38 | +12 ± 7 |
| Starts with a higher / lower score | 11 / 3 | 5 / 3 |

The effect at 200 turns is close to zero because few campaigns reach a siege
by then. `director-siege-commits` covers the fault.

Two other changes were tried and rejected:

- **`launch_margin` 2.0** instead of 1.3, on top of the fix: −5 ± 33 score over
  48 starts, 24 higher and 23 lower. An early gain on 16 starts did not repeat.
- **Five turns of upkeep in reserve** instead of ten: −5 ± 79 score over 16
  starts and 1.6 more cities lost. The Director's large treasury late in the game
  is this reserve, which grows with upkeep.

### Losses in the field (2026-12-22)

The question was why armies fall apart on the march. In complete games on seeds
82001–82016, the Director's units outside cities were attacked 693 times and
366 were lost. Marching armies were the smaller part. Garrison and reserve units
walking between cities made up 206 of the losses. In 139 of those an enemy
that could reach the unit was already visible when it stopped. In 122 it stood alone,
and in 69 it had left a city that same turn.

Three rules were tried on top of the siege fix. None was adopted.

| Rule | Starts | Score, with standard error | Captures |
|---|---:|---:|---:|
| Attack a beatable neighbour before walking on | 32 | −23 ± 21 | −0.7 ± 0.5 |
| The same, also at 60% odds against a cheaper unit | 32 | −10 ± 21 | −0.1 ± 0.5 |
| Attack first, and stay in or return to a city rather than stop alone in reach of an enemy | 48 | +7 ± 17 | −0.2 ± 0.5 |

Making campaign units wait on their way to the muster as well scored −52 ± 31
over 16 starts. Results on single sets of 16 starts disagreed in sign, so judge
later changes to combat on at least 48.

The third rule hardly changed the losses: 21 units a game against 23, and
nearly the same shields. The prize is also small. Over 48 games a field
defence cost the Director about 1,090 shields a game and its attackers 830.
Assaults on cities are the larger opportunity: 25 attacks a game lose 11
units, or 770 shields, for 4.5 captures.

### Guns left behind (2026-12-22)

In complete games on seeds 82001–82016, 46 of the Director's 99 campaigns with
siege units never fired them. Of those, 19 ended first through peace or because
the target changed hands, and 6 took the city anyway. The guns themselves were
the avoidable loss: 90 of the 144 the Director built or took were captured, and
77 of the 83 that could be traced stood on a tile without a defender.

- On the march the army took its infantry's route and an assault tile only
  infantry could enter. Wheeled guns stayed behind alone.
- On the way to the muster each gun walked by itself.

An army with guns now takes a gun's route and attacks from a tile its guns can
reach. A soldier stays with guns that cannot follow. Guns go to the muster with
the soldiers from the same tile, and a lone gun waits in its city while an enemy
soldier is within five tiles. `director-guns-keep-up` covers the march.

The table pairs the Director with and without the change: 540 turns, tiny maps,
Classic in the other seats. Seeds 82001–82016 were used to develop it. Seeds
87001–87048 are fresh.

| Change per game, with standard error | 82001–82016 | 87001–87048 |
|---|---:|---:|
| Score | +25 ± 13 | +42 ± 18 |
| Starts with a higher / lower score | 9 / 3 | 21 / 19 |
| Captures | +1.0 ± 0.5 | +0.3 ± 0.5 |
| Cities lost | −0.2 ± 0.3 | −1.1 ± 0.6 |

On the fresh seeds guns lost to capture fell from 5.4 to 3.5 a game, but the
effect on captures is not clear and the shields lost for each captured city did
not change (133 and 135). The higher score comes from a minority of starts.

Keeping guns with their soldiers on the way home after a campaign was tried on
top and left out: +38 ± 15 score on the fresh seeds, no better than without it.

### Which units assault cities (2026-12-23)

Riflemen (attack 4, 80 shields) made 534 of the Director's city attacks in the
48 games on seeds 87001–87048, more than any other unit. In eight of those games
the orders behind them were traced. Of 44 Rifleman attacks, 29 came from units
ordered as garrisons and 11 from the wartime reserve. None had been ordered for a
campaign. Every city that ordered one could also build a unit with at least the
same attack, nearly always a Longbowman or Medieval Infantry for 40 shields.

Four rules were tried on top of the gun change. None was adopted. Each is paired
with the current Director over 540 turns on tiny maps with Classic in the other
seats.

| Rule | Seeds | Score, with standard error | Captures |
|---|---|---:|---:|
| Only units with at least as much attack as defense assault | 87001–87016 | −38 ± 35 | −1.8 ± 0.7 |
| Rank attackers to build by attack per shield | 87001–87048 | −26 ± 21 | −0.2 ± 0.5 |
| The same, and safe full cities add attackers to the reserve | 87001–87048 | −28 ± 20 | −0.1 ± 0.5 |
| Send the cheaper unit first when odds are within a twentieth | 87001–87048 | +12 ± 15 | +0.4 ± 0.2 |
| The same rule again, on fresh seeds | 89001–89048 | +8 ± 10 | +0.2 ± 0.3 |

The Riflemen are surplus garrisons, so sending them costs no new production.
Barring them saved shields but took fewer cities. The build rules looked better
on the first 16 starts and lost that on the next 32. The cheaper-first rule was
the best of four on its first 48 starts, with more captures in 15 games and
fewer in 3. On fresh seeds that was 10 and 9.
