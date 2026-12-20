# Sonata AI code review

Reviewed upstream `main` at [a0eb5e12](https://github.com/michaelchu/CivCraft/tree/a0eb5e12d7e8d43b68a27fc169f0761115ed7454). All cited files match the local main checkout at `73119022`. The intervening commit changes Genesis map generation, documentation and CI.

## Implementation follow-up on local main

The three high-priority findings below have local fixes. Source links and the original review describe the pre-fix revision.

* **Capacity.** Garrison plans now have a dedicated quota of 223 alongside 32 strategic slots. This keeps the existing one-byte plan count. Overflow goes to the most threatened cities first and the `plan_capacity` trace records rejected requests. Tests cover 31, 32, 33, 35 and 224 cities in both iteration orders, four settlers, a threatened city, a new campaign and save/load. The full-memory fixture fits the 64 KiB seat limit.
* **Treasury.** The guard caps successful disbands at six regardless of building sales and uses each fresh ledger without a second credit. It excludes support-exempt candidates and protects a city's only viable defender. The correction also applies to the legacy profile. Use the pinned revision for historical comparisons.
* **Fog of war.** Observed river crossings use the seat's knowledge of both banks. In a focused regression, hidden road removal previously changed a cost of 2 movement fragments to 18. The corrected cost stays at 2 until the road loss becomes visible.

Validation passed for 109 agent unit tests, 76 movement, map and worker route tests, and one agent API source check. Formatting and whitespace checks passed. No game simulations or saved-game replays were run for this follow-up. The high-priority fixes were committed in `e275cfde`.

### Medium-priority follow-up

* **Reinforcement and route estimates.** Garrison assignment, campaign recalls, home guards, escorts, reserves and healing use wrapped map distances. A route crossing a river on a later turn now uses the moves available at the crossing. Tests cover a translated city, an unwrapped control, and a partially spent unit with and without a bridge.
* **Defence reporting.** The seats analyzer retains historical defence attempts. Version 5 records actual capable defenders, expected timely relief and expected timely production at the last warning. Estimates assume the enemy can move before the next friendly turn. The comparison tool separates losses without a timely response from unknown outcomes in older reports. See [headless analytics](HEADLESS_ANALYTICS.md).
* **Spacing.** Site scoring and reservations respect the campaign minimum from the seat API. The expansion check extends its radius to cover the effective spacing. Boundary tests include profile values 2, 3, 7 and 8.

The follow-up passed 112 agent tests, nine simulator tests, nine seat analytics tests and a Python comparison fixture. No games were run. The science recovery experiment remains optional and tuning values are unchanged.

## Original assessment

**Recommendation — keep Sonata available and address planning capacity, treasury limits and route fairness before making it the default.** Hold off on further balance changes until these paths are covered. A stronger defence weight cannot assign a unit to a plan that was never created. A better win rate would tell us little about whether two seats see the same information.

This was a read-only review of planning, memory, economy, movement, profiles, evaluation and relevant tests, supplemented by an existing pre-merge save. No builds, tests or simulations were run. The examples below are proposed regression cases. Only the capacity finding has a counted in-game example here. None of these findings establishes why a particular match ended as it did.

## 1. High — Large empires can lose access to emergency planning

[constants.rs:18](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/constants.rs#L18) sets a shared limit of 32. [memory.rs:668–715](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/memory.rs#L668-L715) can retain occupied plans and declines new ones at capacity. [plans.rs:192–210](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L192-L210) and [plans.rs:249–284](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L249-L284) give settlers and per-city garrisons access before later military planning. Garrison creation follows city iteration order. Threat sorting happens **after** allocation in [plans.rs:447–456](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L447-L456). Both routine assignment and [relief.rs:130–142](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/relief.rs#L130-L142) can skip a threatened city with no plan. A new campaign can also exit at [campaigns.rs:1539–1542](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/campaigns.rs#L1539-L1542).

### Evidence from the existing turn 318 save

| Zululand, seed 73014, seat 1 | Count |
|---|---:|
| Owned cities | 35 |
| Occupied garrison plans with distinct owned cities | 28 |
| Occupied settler plans | 4 |
| Free slots | 0 |
| Cities without garrison plans | 7 |
| Of those, cities with an Impi present | 7 |

The seven city IDs were 67, 69, 71, 72, 73, 76 and 77. All plans had at least one living member and expiry at or after turn 318. Settlers 439, 443, 452 and 454 held the four settler plans. I decoded the version 10 memory prefix using [memory.rs:153–178](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/memory.rs#L153-L178) and [memory.rs:812–866](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/memory.rs#L812-L866) and cross-checked city and unit IDs against the initial snapshot of the earlier Wealth control replay. The source was `zululand-318.save`, SHA-256 `f86ab5970afd6749ec940b5dd4b22bfc41380d4477eda2d25e960b268c0544a4`. This is a historical snapshot. Plan turnover can change which cities are affected on the next turn.

Physical defence still counts in [plans.rs:653–675](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L653-L675). The risk arises when a city needs help or a new operation needs a slot. Even enabling timely relief cannot guarantee access. Repeated site selection before a failed allocation in [plans.rs:249–255](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L249-L255) and [tactics.rs:60–69](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/tactics.rs#L60-L69) can also waste work.

**Recommendation.** Store routine garrison assignments by city separately from strategic plans. As an interim step, prioritize emergency needs before assigning scarce slots, reserve room for new operations and trace rejected requests by type and target. Check serialized memory size and old-save compatibility before increasing any limit.

**Acceptance test.** Exercise 31, 32 and 33 occupied or requested slots, then 35 cities with four active settlers. Threaten the last city, request a campaign and reverse the city order. Verify emergency assignment is stable, strategic capacity remains available, rejected requests are reported and a save/load round trip preserves assignments.

## 2. High — Treasury protection can exceed the disband cap and overstate savings

These are independent problems in [economy.rs:1026–1126](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/economy.rs#L1026-L1126).

* **All profiles.** [constants.rs:108–118](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/constants.rs#L108-L118) sets three sales and six disbands per turn. The loop allows nine iterations and tracks sales separately. There is no equivalent disband counter. With no sale candidates, a persistent shortfall and nine eligible units, all nine iterations can disband a unit. This is a reachable bound from the code, not a count observed in a match.
* **Legacy forecast with government budgeting off.** The [baseline.toml:57–61](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/data/agents/sonata/baseline.toml#L57-L61) settings select this path. Each iteration rebuilds the ledger using the current unit count in [economy.rs:218–239](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/economy.rs#L218-L239). The extra accumulated credit for removed units can then count the same savings again. For example, outside anarchy, a projection of 21 that rises to 22 after removing one paid unit can register as 23 and satisfy the guard early. This misses the intended buffer by one gold. It does not establish bankruptcy. The comment explicitly retains this behavior for compatibility.

**Recommendation.** Enforce the successful disband count independently of sales and attempts. Then use one fresh projection per iteration. Preserve a versioned legacy benchmark for comparison. Check that removing a reserve or explorer cannot strip a threatened city of its last viable defender. The reserve path bypasses the fallback's headcount check, and that check counts all military units. Compare [defense.rs:199–201](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/defense.rs#L199-L201).

**Acceptance test.** With zero, one and three successful sales, maintain a deficit and offer nine paid reserves. Require at most six successful disbands. Include a rejected command, a support-exempt unit, a transition to free support, anarchy and a sole local defender. Compare projected savings after each removal with the fresh budget.

## 3. High — Shared route estimates can reveal hidden bridge changes

[sim/agent_api/view/map.rs:111–144](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/agent_api/view/map.rs#L111-L144) supplies the observing seat to the route search. [sim/mobility/movement.rs:396–444](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/mobility/movement.rs#L396-L444) prices the step with observed information but then calls a river helper that reads both live tiles. [sim/mobility/movement.rs:472–484](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/mobility/movement.rs#L472-L484) uses road state on both banks to decide whether the crossing ends movement. A road pillaged behind fog can therefore change the estimated arrival time while the seat remembers the same bridge. This is a shared simulator issue. I found no evidence that Sonata deliberately exploits it.

**Recommendation and test.** Pass the two observed tiles to the existing tile-based river check for observed routes. Keep live movement authoritative. Construct two otherwise identical worlds with Engineering, a remembered bridge and a forced crossing followed by another step. Pillage one bank out of sight in only one world. The seat should see identical estimates until the tiles are revealed, then see the appropriate difference.

## 4. Medium — Two distance errors can make reinforcement estimates unreliable

**Map seam.** [defense.rs:237–245](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/defense.rs#L237-L245) accounts for wrapping. The ordinary garrison selector in [plans.rs:475–484](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/plans.rs#L475-L484) uses [geometry.rs:106–113](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/geometry.rs#L106-L113), which does not. On a horizontally wrapped width-30 map, defenders at x=29 and x=3 on the same row as a city at x=0 are one and three steps away. The selector scores them as 29 and three. This can mark the nearest unit late and send the farther unit. The optional relief path uses better geometry in [relief.rs:170–184](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/relief.rs#L170-L184).

Use the existing [geometry.rs:44–54](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/geometry.rs#L44-L54) grid helper for map distances. Translate an otherwise identical threat and two equally capable defenders across the seam and require the same choice. Include an unwrapped control.

**Future turns.** [sim/mobility/movement/routes.rs:163–213](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/mobility/movement/routes.rs#L163-L213) updates the scratch unit's coordinates and calculates remaining moves for each search node. Its moves-left field still holds the original value. [sim/mobility/movement.rs:411–423](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/mobility/movement.rs#L411-L423) uses that field to consume the rest of a turn at an unbridged river. A fast unit starting partly spent can be charged too little when it reaches a river on a later turn.

Pass the node's remaining moves into the crossing calculation. Test a unit with one move left, a full allowance next turn, an early crossing that turn and one cheap step beyond. Compare the estimate with legal movement turn by turn. Cover a bridged control separately from the fog test.

## 5. Medium — The defence score measures attempts more generously than readiness

[audit.rs:85–130](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/audit.rs#L85-L130) sets `defended` for any standing land military unit, any off-site garrison assignee, or a defender or walls in production. Neither travel time nor build completion is required. [seats.rs:293–306](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-headless/src/analytics/analyzers/seats.rs#L293-L306) and [seats.rs:359–366](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-headless/src/analytics/analyzers/seats.rs#L359-L366) aggregate warnings across an episode. A single positive warning can carry through to the loss metric used in [sonata-game.jq:58–59](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/scripts/sonata-game.jq#L58-L59). [compare-sonata.py:89–97](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/scripts/compare-sonata.py#L89-L97) adds a useful last-warning diagnostic, but assignments alone cannot show who arrived.

**Recommendation.** Keep the existing effort metric for historical comparisons. Report capable defenders present, relief expected before the threat, production expected in time and defenders actually present at the last observable warning separately. Reuse the travel checks in [defense.rs:810–824](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/defense.rs#L810-L824). Report unknown outcomes explicitly.

**Acceptance test.** Give a city one turn of warning, a unit three turns away and walls due in four. Count an attempt and zero timely responses. Repeat with a defender that arrives, and with an early assignment cancelled before the loss.

## 6. Medium — Accepted spacing settings can defeat expansion checks

[profile.rs:51](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/profile.rs#L51) accepts minimum city spacing from 2 through 8. [strategy.rs:44](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/strategy.rs#L44) and [strategy.rs:216–233](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/strategy.rs#L216-L233) use a search radius of seven. At eight, [sites.rs:372–405](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/sites.rs#L372-L405) scans an empty range and always reports no good site through this check. At two, [sites.rs:299–301](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/sites.rs#L299-L301) can allow reservations closer together than the campaign minimum of three in [native/economy.rs:72](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-rules/src/rules/native/economy.rs#L72). Actual founding remains subject to [sim/agent_api/view.rs:489–504](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/agent_api/view.rs#L489-L504).

**Recommendation and test.** Derive effective spacing from the active rules and either extend the search radius or reject incompatible profiles with a clear diagnostic. Test 2, 3, 7 and 8 with reachable legal land at the boundary. Verify that a reserved pair can eventually be founded and that the strategy check sees a valid site at the configured distance.

## What to tune after correctness fixes

The evidence points to distinct causes. Plan capacity and disband accounting belong to Sonata. Fog and river timing belong to shared movement. The legacy forecast is a Sonata compatibility choice. Its unit-count approximation differs from the simulator's support calculation in [sim/agent_api/view/cities.rs:338–363](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-sim/src/sim/agent_api/view/cities.rs#L338-L363). These differences can affect decisions under Civ III-style rules. This review cannot attribute historical results to a rules change or to inherited Freeciv behavior.

One worthwhile **experiment** is science recovery after unrest. [sonata.rs:129–135](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata.rs#L129-L135) runs strategy review before economic management despite the nearby ordering comment. [economy.rs:403–419](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/economy.rs#L403-L419) sets rates before calming cities. The optional recovery policy in [economy.rs:851–925](https://github.com/michaelchu/CivCraft/blob/a0eb5e12d7e8d43b68a27fc169f0761115ed7454/crates/civcraft-agents/src/sonata/economy.rs#L851-L925) skips a rate one step below the floor and excludes candidates reaching it. With a floor of 40 and a starting rate of 30, recovery never tests an affordable 40. This is a narrow policy choice, not proof of lost research. Use a one-turn fixture with known post-calming income and compare the current choice to an opt-in candidate at the floor, preserving reserve and revolution safeguards.

## Suggested sequence

1. Capture failing deterministic fixtures for capacity, disband limits and hidden bridges. Correct those paths independently so each change has a clear effect.
2. Fix distance and spacing boundaries. Separate attempted defence from timely defence before comparing profiles.
3. Use short saved-turn checks for treasury and allocation. Record plan refusals, units removed, projected versus realized income and timely defenders. Change one profile choice at a time. No full-game sweep is needed to verify the issues above.
