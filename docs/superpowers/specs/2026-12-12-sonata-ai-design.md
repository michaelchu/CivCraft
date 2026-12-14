# Sonata: a new computer player

Status: **approved by the owner** (2026-12-13). Drafted 2026-12-12 against
`claude/sleepy-babbage-gk2iwd` after the AI interface work
([`2026-12-12-ai-interface-design.md`](2026-12-12-ai-interface-design.md), "the interface
spec"), and revised 2026-12-13 after a review of `d29f01cc` against the implemented
`agent_api`. Its name is `sonata`, registered as `AgentId(2)`.

Every equation and constant below is a starting value, to be tuned against the harness
only with the owner. None comes from a Civ III or Freeciv source unless it says so; the
AI's policy is custom, as the interface spec allows. Constants are collected in
[Constants](#constants) so they can be tuned in one place.

## Intent

The owner wants an AI that plays the game well: it should run intelligent military
campaigns with the units it has, and it must not repeat the classic AI's structural faults
(war plans that never expire, government flip-flops, armies with no job). It plays through
`agent_api` alone, as any agent must.

## Goals

- Play well, by the checks in [Evaluation](#evaluation). Beating the classic AI is not
  required (owner decision, 2026-12-12); the classic AI is a reference, not a gate.
- Plan campaigns: choose a target, gather a force from the units it has, take the city or
  withdraw.
- Design out the three classic faults (see [Faults designed out](#faults-designed-out)).
- Planning ahead (imagined games) stays only where it measurably earns its cost.

## Non-goals

- Changing game rules, the interface layers or the classic AI.
- Playing on the desktop (a later stage of the interface spec).
- Learning from past games: no trained weights, no files outside the saved memory slot.
- Barbarians, auto-work, auto-explore and the city governor.

## Anti-goals

- Reading anything a person in the seat could not know (the interface's fog rules apply to
  every new view query).
- A plan or posture that can stay in force forever without being re-decided.
- A military unit with no assignment at the end of the agent's turn.

## Structure: three layers

| Layer | Runs | Decides | Saved in memory |
| --- | --- | --- | --- |
| **Strategy** | At a review turn (every `REVIEW_TURNS`), or early on a trigger | Posture, research direction, government | Posture, the turn it was set, next review turn |
| **Plans** | Every turn; plans span many turns | Settling, worker jobs, exploration, defense, campaigns | Each plan: id, kind, goal, units, phase, expiry |
| **Tactics** | Every turn, unit by unit | Concrete `Command`s through `SeatTurn::apply` | Nothing |

Early review triggers: a war declared on us or by us, a city lost or taken, a new
government available, a campaign ended.

Code lives in `crates/civcraft-agents/src/sonata/`, one module per layer plus `memory`
and `odds`. Off-turn `Prompt`s are answered by the same layers (production by the plan
layer, research and government by the strategy layer, deals by a diplomacy module).

## Memory

A versioned, compact binary encoding (a version byte first; an unknown version is read as
empty, so the agent starts fresh rather than misreading). Contents:

- posture, its start turn and next review turn;
- plans (up to `MAX_PLANS`), each with an expiry turn;
- unit assignments (unit id → plan id);
- a short history of rivals seen (last seen strength, last war) for threat estimates;
- the cities suspected of a SAM Battery (wave 8B, version 7; up to `MAX_SAM_SUSPECTS`).
- voyages (wave 10, version 8; up to `MAX_VOYAGES`): for each running amphibious campaign
  or fleet coming home, its plan (0 once the campaign ended), stage, port, anchorage,
  landing tile, stage start turn, ships (up to `MAX_VOYAGE_SHIPS`) and cargo; and the
  transports and escorts the cities are asked for (E20).
- city notes (wave 13, version 9; up to `MAX_CITY_NOTES`, beyond which a city counts as old): for each city we hold, the turn
  it became ours, its size at our last turn and the last turn it lost citizens (E9's
  growing cities). A version-8 memory still reads, with no notes; the cities it holds
  then count as old.

Budget: well under the 64 KiB `MAX_MEMORY_BYTES`. A plan whose units are all gone or whose
expiry has passed is dropped when memory is read.

## Equations

### E1. Combat odds

This one follows the game's rules exactly (`fight_combat_rounds` in
`crates/civcraft-sim/src/sim/military/combat.rs`): each round the attacker wins with
probability

```
p = A / (A + D)
```

where A and D are the attack and defence powers after all modifiers, and the loser of a
round loses 1 hit point. With attacker hit points `a` and defender hit points `d`, the
attacker wins if it takes `d` rounds before losing `a`:

```
P_win(A, D, a, d) = Σ_{k=0}^{a-1}  C(d-1+k, k) · p^d · (1-p)^k
```

Retreat (fast units) is ignored: it only turns some losses into survivals, so `P_win`
slightly overstates the risk of losing a unit. Armies use the summed hit point pool with
the fighting member's powers, which is an approximation as members change mid-battle.

The agent needs A and D from the game (see [View additions](#view-additions)); it computes
`P_win` itself.

### E2. Should a unit attack?

```
EV = P_win · V_target − (1 − P_win) · V_self
attack if  EV > 0  and  P_win ≥ θ
```

- `V_self` = the unit's shield cost × (its hp / max hp), plus `VETERAN_BONUS` per rank.
- `V_target` = the defender's shield cost, plus the city's value (E4) if this attack can
  take a city whose last defender it is.
- `θ = ATTACK_MIN_ODDS` normally, `SIEGE_MIN_ODDS` in a campaign's siege phase (a siege
  accepts worse single fights because the next attacker finishes a weakened defender).
- **Assault as a whole** (wave 6A, owner decision 2026-12-13). In a siege, when no single
  attack passes the test above, the attackers beside the city still attack, best chance
  first, while E5's walk with damage carried over gives the ones left at least
  `ASSAULT_CAPTURE_ODDS` of taking the city this turn and a positive expected value:
  `P_capture · V_city + Σ P(defender killed) · its cost − Σ P(attacker lost) · V_self`.
  The test is repeated after every attack with the hit points the fights left.

### E3. City site score

For a candidate tile, over the 21 tiles of the city's fat cross (Civ III radius):

```
S_tile  = W_FOOD · f + W_SHIELD · s + W_TRADE · t          (best of worked yields, with the improvement a worker would add)
S_site  = Σ the best (size_goal) tiles' S_tile
        + B_FRESH_WATER   if river or lake (no Aqueduct needed to size 12)
        + B_COAST         if coastal
        + B_RESOURCE      per luxury or strategic resource in the cross
        − P_OVERLAP       per tile already in one of our cities' crosses
        − P_DISTANCE · distance to the capital                (corruption)
        − P_TRAVEL   · settler travel turns
```

`f`, `s` and `t` are the tile's yields under the seat's current government, from the view's
tile-yield query, so the Despotism penalty (a tile making more than 2 of anything loses one)
is counted: irrigated Grassland scores 2 food under Despotism, not 3.

The weights change with the era (owner decision, 2026-12-13, on the agent's
recommendation): `W_FOOD : W_SHIELD : W_TRADE` is 4 : 2 : 1 in the Ancient era, when growth
and Settlers matter most, and 2 : 2 : 1 from the Middle Ages on, when production and
science catch up. One food is worth two shields early and one shield later.

`size_goal` = 6 (the size limit without an Aqueduct). A site must be at least
`MIN_CITY_SPACING` tiles from our other cities and allowed by `can_found_at`. When two
sites score within `SITE_TIE_PERCENT` of each other, an imagined game settles both for
`SITE_IMAGINE_TURNS` and keeps the one with more food and shields (as the scripted agent
does now).

**Site tie-break (wave 9; switched off, `SITE_TIE_BREAK`).** E3's choice is the best exact
score as before; the sites whose first guess still lies within `SITE_TIE_PERCENT` of it are
then scored too, within the same `PATH_TRIES`. The two sites are E3's choice and the best
other site within `SITE_TIE_PERCENT` of it (above or below: a road can make the exact
travel shorter than the guess) and at least `SITE_TIE_MIN_APART` from it (next-door tiles
share nearly all of their cross and tie most of the time). Each is played in its own imagined game: the settler walks
there and founds, and the score is the new city's food and shield surplus averaged over the
imagined turns it stands, read from the city screen. The higher score wins; equal keeps
E3's choice. A site is played `SITE_IMAGINE_TURNS` when the turn's budget has them after
the sieges' share (see "Planning ahead in campaigns"), otherwise as many as are left, down
to `SITE_IMAGINE_MIN_TURNS`; below that, or when either site cannot be founded inside the
window (its travel is at least the turns played), or when the seat cannot imagine, E3's
choice stands. The tie-break leaves a `site_tie_break` trace. It did not earn its cost in
the on/off comparison (see the wave 9 owner decision), so `SITE_TIE_BREAK` is false and E3's
choice always stands; the code and the `sonata-site-imagine` scenario remain for a better
measure.

**Front sites (wave 6B).** No site lies within `FRONT_SITE_RADIUS` of a city of a rival at
war with us or warned to prepare war (E7's menace 2), nor within `HOSTILE_SITE_RADIUS` of a
seen attacker of a nation at war with us; a site that near a rival menacing at level 1
loses `P_MENACE_SITE`. In the 12-seed evidence every city founded on such a front started
at size 1 with no defender and was walked into.

**Sites in a war (wave 8C).** A rival at war with us counts as menace 2 for the front-site
rule even when E7 takes our border off the front because we outmatch it (a new city starts
at size 1 and the weaker rival still walks in). While we are at war, a settler checks its
site against E3 each turn and, if the site no longer passes (a front or a seen enemy came
near), chooses another; with none, it waits in the nearest of our cities instead of walking
into the fog. In the wave-8 games eight cities founded during a war on sites chosen in
peace were lost at size 1, most within 15 turns.

### E4. City value (for campaign targets)

```
V_city = K_SIZE · size + K_WONDER · wonders_known + K_RESOURCE · resources_in_cross
         + K_CAPITAL if it is a capital
```

Only what the seat has seen counts; a city last seen long ago keeps its last seen size.

### E5. Campaign target and launch

For each known rival city reachable by land (or by sea with transports we own or can build, E20):

```
score = V_city / (1 + ETA / ETA_SCALE) · hold_factor
```

- `ETA` = travel turns of the slowest unit in the force to the staging tile, then the city.
- `hold_factor` = 1 if the city is within `HOLD_DISTANCE` of one of ours, else
  `FAR_HOLD_FACTOR` (a far city is hard to keep).

**Defenders assumed.** While the city is in live sight, the defenders are the units seen
in it (none seen means it is empty). Otherwise:

```
defenders_est = max(defenders_last_seen, 1 + floor(size / GARRISON_PER_SIZE))
```

(wave 7A: in a city of size 2 or more, at least the average number of defenders seen in
r's other known cities, capped at `MIN_ASSUMED_DEFENDERS`; most cities first seen on a
force's arrival in the 12-seed games held two, against an estimate of one) and each unseen defender is assumed to be the best
defensive unit r is known to field (the
best seen of r's units, else our own best defender as a guess at r's era). Wave 6A: an
unseen defender has one veteran rank (one hit point) above its kind when any of r's land
soldiers in sight shows more hit points than its kind; in the 12-seed games the defenders
first seen on arrival were mostly veteran or elite, and campaigns launched on regular
ones aborted as soon as the city came into sight.

**Expected kills.** Defenders are taken best first, the best defender of the city meaning
the one the game would pick (`defence power × hp`). Attackers are ordered by `P_win`
against the best defender, best first; one below `ASSAULT_FLOOR_ODDS` is left out (a
siege does not send it). Wave 7A: only units stronger in attack than in defence count
(Archers, Swordsmen, Horsemen, Legionaries, Knights and their successors); a Spearman or
other defender may escort a force but adds nothing to `K`, so a campaign is launched,
and its missing units built, with real attackers. Once a campaign is under way (E6's
check in sight, and the siege's assault) the floor is `COMMITTED_FLOOR_ODDS` instead:
an attacker that rarely wins still wears the defender down for the next.
When the force brings siege units against Walls that take the shots, an attacker is judged
against the defender behind the fallen Walls, softened by the shots that land after them
(wave 6A); without siege units, against the Walls standing.

Wave 6A (owner decision 2026-12-13) replaces the first version's walk, which added whole
chances and counted nothing for an attacker below `SIEGE_MIN_ODDS`, with one that carries
the damage a losing attacker does. The state is a distribution over (defenders fallen,
hit points of the current defender). Each attacker in turn fights the current defender
with E1's round odds; a win moves the mass to the next defender at its starting hit
points, a loss leaves the defender with the hit points the battle left it (the attacker
falls after the defender has lost `j` with chance `C(a − 1 + j, j) · p^j · q^a`). Past the
last real defender the walk continues against fresh copies of it, so a force with more
than enough reads above the number of defenders:

```
K = Σ_k k · P(k defenders fallen)          P_capture = P(every real defender fallen)
launch if  K ≥ UNSEEN_MARGIN · defenders_est  and  the force has a unit that can take the city
```

When no target is launchable the cities build what one still needs (E9's campaign
demand). Wave 7A: the demand is for the best-scored target whose needs fit the build caps
(`MUSTER_MAX_BUILD` attackers, `MAX_SIEGE_BUILD` siege units), not only the best target,
whose needs past the caps used to leave the cities building nothing for any campaign.

Three Swordsmen against a fortified Spearman on Hills behind Walls each win about one
fight in four, so the first walk read `K = 0`; the new one takes the city four times in
five, as the game's own combat would.

Bombardment (E18) planned before the assault lowers each defender's hp first. A defender's
power, when the game cannot forecast it (an unseen defender, a unit still to build), goes
through the game's stages in turn: terrain, then the city-size bonus plus Walls
(`WALLS_PERCENT`, wave 6A, when the city shows them), then the river, then fortification.
`UNSEEN_MARGIN` covers defenders we cannot see. A campaign is started against a rival
we are at war with, including one E13 has just decided to declare war on.

**Muster and march** (wave 7A). The force gathers in the staging city (our city nearest
the target; within `MARCH_GATHER_RADIUS` of it counts as gathered, and `MUSTER_WAIT` turns
end the muster in any case), then marches as one stack behind its best defender at the
pace of its slowest unit. The leader waits for members on their way within
`MARCH_GATHER_RADIUS`; members farther behind walk to it alone. In the 12-seed games
attackers that waited alone in the field, or walked ahead of the siege units and waited
beside the target, were picked off one by one.

### E6. Campaign abort and expiry

```
expiry = launch_turn + 2 · ETA + EXPIRY_SLACK
abort if  losses_strength > ABORT_LOSS_SHARE · committed_strength
       or K (recomputed) < CAMPAIGN_HOLD_SHARE · defenders_est     (wave 7A; was defenders_est)
       or turn ≥ expiry
```

**Hold and reinforce** (wave 7A). A campaign in sight of its target whose `K` lies between
`CAMPAIGN_HOLD_SHARE · defenders` and `UNSEEN_MARGIN · defenders` holds where it stands
(the march stops; the siege keeps firing) and free strike and siege units in the reserve
join it, nearest first, until `K` reaches the margin. In the 12-seed games most aborts on
sight read `K` between 0.75 and 1.0 of two seen defenders, against the one estimated at
launch, and the force went home with every unit alive.

`defenders_est` is as in E5: until the force sees the city it is the estimate that launched
the campaign, so the K check only fires if the force itself has shrunk; once the city is in
sight, the real defenders replace it.

Wave 7A: that `K` uses `COMMITTED_FLOOR_ODDS` (E5). Under the launch floor, Archers
against a veteran Pikeman fortified on Hills behind Walls read `K = 0` and every campaign
that met one aborted on sight, its siege units never having fired.

Wave 6A: the K check runs only while the city is in sight. Out of sight, recomputing `K`
from unit stats gave a different (often far lower) figure than the game's forecast of the
defenders seen at launch, and campaigns aborted on the way with nothing changed; a
shrinking force is the losses check's to judge.

where strength = Σ attack × hp / max hp (wave 7A: for the losses check, Σ attack of the
living members, so only units lost count; wounded members heal by E19 and rejoin, and a
force bombarded on its way had aborted with every unit alive). Wave 11: a campaign reduced
to one member, its only plan unit, aborts on losses unless it stands at its siege
(`LONE_MEMBER_ABORTS`); the losses check never fires for a force of two that lost one, and
such a lone Archer marched on until it fell too. On abort, units fall back to the nearest own city
and return to the reserve. A finished campaign (city taken or aborted) is a strategy
review trigger.

### E7. City threat and garrison

For each own city, enemy units that could reach it within `THREAT_TURNS`:

```
T = Σ_enemies P_win(enemy vs our best defender in the city)
defenders_needed = max(MIN_GARRISON, ceil(T) + 1)
```

Missing defenders are bought, moved in from the reserve or built, in that order of speed.
Units in a campaign are pulled back only if `T` exceeds the city's defenders by
`RECALL_MARGIN` and the city is worth more than the campaign target.

**Front and quality (waves 5B and 6B).** A rival menaces us at level 2 while at war with us
or warned to prepare war, at level 1 while hostile or expected aggressive (E14); a city
within `HOLD_DISTANCE` of a menacing rival's city is on its front and keeps
`FRONT_MENACED_EXTRA` more defenders (`+ FRONT_WARNED_EXTRA` at level 2). Wave 6B:

- Level-1 extras are kept only while the treasury carries them: the garrisons' total need
  stays within the units the free support and E9's spare gold (or the treasury beyond
  `RUSH_RESERVE_GOLD` for `UNIT_CARRY_TURNS`) pay for. Level-2 extras, the seen threat and
  the minimum are always kept.
- A unit is *outdated* when the best defender the city can build defends at least twice as
  well and attacks as well (a Warrior next to a Spearman). On a front, in a seen enemy's
  reach, or wherever units cost gold beyond the free support, it counts as half a defender,
  so a real one is built; the old one then leaves the garrison for the reserve, and up to
  `MAX_RETIRES_PER_TURN` outdated reserve units a turn are upgraded (if the purchase floor
  allows) or disbanded in a city for shields.
- City Walls are built on a level-2 front only once a defender stands in the city; an empty
  city buys (or, at size 2 or more, pop-rushes) its first defender whatever else it lacks.
- *Outclassed*: a menacing rival is seen with, or knows the advance of, an attacker whose
  attack beats the defence of our best buildable defender. Walls on a level-1 front are
  then valued as on a level-2 one, and E16's defensive advance gets `OUTCLASSED_TECH_FACTOR`.
- A Worker costs a citizen: a city on a front or within a seen enemy's reach builds one only
  if it keeps `FRONT_WORKER_KEEPS` citizens (elsewhere 1). Front Workers are the ones
  captured, and replacing them kept small front cities at size 1.

**Home guard (wave 7B).** Each turn, after the garrisons are filled, the plan layer lists the
cities whose garrison members that can be there in time fall short of what the city keeps:
its whole `defenders_needed` while a seen enemy can reach it, `defenders_needed −
FRONT_WARNED_EXTRA` on the front of a war (or a warned one) with no enemy in sight, nothing
elsewhere (those garrisons fill from the reserve as before). For each such city, the most
urgent first, as many of the free units nearest it as it lacks stay out of any campaign
(E5's force, and E13's opportunity); the plan layer moves them in on its next turn. In the
wave-6 games a campaign that took its city relaunched at once with every unit it freed,
while a front city stood two defenders short through a ten-turn siege and fell.

- A city an enemy at war with us can reach, short of defenders that can be there in time,
  also takes back units of a campaign still mustering (not yet marching) that can arrive
  before the enemy, the nearest first.
- While such a city is short, it builds a defender rather than City Walls: E7's response
  switched it to a defender each turn and the front rule back to Walls, crossing categories
  and halving the box.
- Under a government that hurries with citizens, a city an enemy can attack on its next
  move hurries its defender down to size 1, however many it lacks (`RUSH_MAX_GAP` still
  bounds gold): a citizen costs less than the city.
- **Workers stay out of reach.** A Worker that a seen land attacker at war with us could
  reach before our next move (its moves plus `WORKER_DANGER_STEPS`), with no city of ours
  and none of our defenders on its tile, walks to the nearest of our cities; no Worker
  starts a job or walks to a tile so exposed. Two wave-6 games lost 27 and 55 Workers to the
  same few enemy units, each rebuilt for a citizen of a young city, and seed 7 failed the
  growth check.
- **Wave 8C: no stop in the open.** While an enemy is in sight, a Worker walks only to a
  tile it reaches this turn: a longer walk stops on tiles the exposure check never saw (in
  seed 7 one Archer beside such a stop took five Workers in seven turns, and the seat lost
  19 Workers and built 23 where wave 7 built 7). A fleeing Worker heads for the city it
  reaches soonest by its route, not the nearest by distance. Workers lost over the 12 games
  fell from 61 to 2, and seed 7's growth check passes again.

### E8. Posture

Posture is one of **Expand**, **Build**, **War**, **Recover**. At each review:

```
M_r = our_military_strength / strength_r                  (strength as in E6)
strength_r = max(seen_now_r, remembered_r · STRENGTH_DECAY^(turns since seen),
                 STRENGTH_PER_CITY · max(cities_known_r, 1))
```

The floor keeps `M_r` finite for a rival met but not currently in sight, even one whose
cities we have never seen (met through a wandering scout); the remembered
strength is the rival history in memory.

- **Recover** if treasury is negative, a city is in disorder for 2+ turns, or we lost a
  city since the last review while at peace (a city lost in a war stays the War
  posture's business; owner-approved 2026-12-13).
- else **War** while on a **war footing**: at war with anyone (E13 decides which wars to
  start and end), or (wave 8A) at peace with a rival that took one of our cities in a
  war we have not yet stopped remembering (`lost_in_war` above 0). The classic AI
  re-declared war 8 to 13 turns after most peaces, so a peace right after a lost war is
  not taken as the end of the danger. `lost_in_war` halves at a review only once the
  peace is `REVIEW_TURNS` old.
- else **Expand** while good sites remain (E3 score above `SITE_MIN_SCORE`), or (wave 11)
  while we hold fewer than `OPENING_CITIES` cities and unexplored land lies near them
  (`frontier_near`): the first review often saw too little land to find a site.
- else **Build**.

Posture holds until the next review; only a trigger shortens it.

### E9. Build choice

```
u(item) = posture_weight(category) · value(item) / turns_to_build(item)
```

Categories: settler, worker, defender, attacker, transport, growth, science, gold, culture,
happiness, wonder. Values come from the plan layer's demands (a campaign's missing units,
a garrison gap from E7, a site from E3) rather than from a fixed list. The game's
production switch penalty (half the shields across categories) is applied to rivals of the
current build, as the classic AI does.

Wave 11: while the posture is Expand and no Settler is alive or in production, one city a
turn switches to a Settler when the switch loses at most `SETTLER_SWITCH_LOSS` shields, the
city is out of a seen enemy's reach, guarded, not building a wonder or a defender it needs,
and can spare the citizens (the citizen rule above); the one with the most shields is
chosen (`plans::settler_switch`). Before, a city chose again only when its build finished,
and a Granary or Temple started at the Build posture held up the Settler for up to 20
turns.

Wave 13 (growing cities): once we hold `SETTLER_LEAVES_FROM` cities, a city held fewer
than `GROWING_CITY_TURNS` (60, the Evaluation's `GROWTH_TURNS`) turns is growing. A growing
city that lost citizens (a Worker or Settler paid, a citizen hurried, starved or killed:
any fall in size between our turns, kept in the memory's city notes) builds no Worker or
Settler for `CITIZEN_REST_TURNS` (20) turns, nor while it is still below the size it had
then; and it builds a Worker only if it keeps `FRONT_WORKER_KEEPS` citizens, as a front
city does. The same rule holds for `settler_switch` and the founding check's `able`. In the
wave-12 games young cities paid citizens again and again: seed 3's city founded on turn
138 paid four in 57 turns (a Worker, a Settler and a Worker in the 17 turns before it was
measured), seed 11's founded on turn 136 two Settlers and a Worker by its 60th, and the
growth check failed. Older cities pay as before, so expansion goes on from them. A softer
rule (a resting city could still pay if it kept three citizens) and a harder one (no
growing city pays at all) were tried: the first brought back two failed checks, the
second cut the final cities of the 24 games from 297 to 231.

E9's affordability counts new upkeep against the net at `BUILD_TAX_CAP` (wave 8C: 60%, the
rest of E15's science floor; before, 70% or the current tax if higher). The "or higher" was
a ratchet: units bought at a high tax raised the tax again, and seed 7 went from 9 units to
45 in 50 turns with seven cities, their upkeep two thirds of its trade and science at 0.

### E10. Government switch

At a review only:

```
switch to g if  (V_g − V_now) · HORIZON  >  anarchy_turns · V_now · (1 + SWITCH_MARGIN)
```

`V` = estimated per-turn food + shields + trade of the empire under that government (from
the view's government data, see below), less the gold our units would cost under it beyond
its free support (wave 6B: under Republic, with one free unit a town, a seat with two or
three soldiers a city taxed at 100% for 60 turns and researched nothing). After a switch the next government review is at
least `GOV_COMMIT_TURNS` away.

Wave 8A (the Despotism trap: Sonata stayed in Despotism all 200 turns in 10 of 12 games,
sitting on 100 to 400 gold it could not spend while besieged cities fell) replaced the
test with what the switch gains and what the anarchy really costs:

```
switch to g if  gain ≥ GOV_MIN_GAIN · V_now
           and  gain · HORIZON  >  anarchy_turns · max(0, V_now − V_anarchy) · (1 + SWITCH_MARGIN)
gain = V_g − V_now
V_g  = (food + shields + trade − unit_gold_g + hurry_g) · (1 − WEARINESS_SHARE · weariness_g)
hurry_g = GOLD_HURRY_SHARE · shields_g   if g hurries with gold (Monarchy, Republic,
          Democracy), else 0
V_anarchy = anarchy food + shields − every unit's gold + the building upkeep it does not charge
```

- Every number comes from the view: `government_estimate(g)` gives the food, shields and
  trade of our cities under any government (Anarchy included, with the Despotism tile
  penalty, corruption and the rate limits of each), `unit_gold_under(g)` the units' gold
  beyond its free support, `expected_anarchy_turns()` the anarchy's length as the rules
  give it to the seat.
- The anarchy is charged what it loses against now, not all of `V_now` for each turn:
  food and shields go on through it. The gain counts over `HORIZON` (60) turns: it lasts
  the rest of the game, and the government is not reviewed again for `GOV_COMMIT_TURNS`.
- Gold hurrying is worth a quarter of the shields: the tax beyond upkeep becomes
  defenders and walls where under Despotism it piles up. (Counting it twice on a war
  footing was tried; over the 12 games cities lost rose from 24 to 27 and it was
  dropped.)
- War weariness is charged always, not only at war: Sonata was at war in 11 of the 12
  games, and seed 5 took The Republic at peace and lost 19 cities in the wars after.
- On a war footing the anarchy's loss counts `WAR_ANARCHY_FACTOR` times (its tax and
  hurrying are what a war needs).
- Despotism is never a target (it gains on nothing but free units; seed 5 went back to it
  at war and paid a second anarchy for Monarchy later). The cities must bear the new
  government (no war-weary government at war, no city rioting) and the tax carry its
  upkeep, as before.
- The revolution waits for the **anarchy bill** in hand: the anarchy's turns of unit
  upkeep (every unit costs gold, no tax comes in, buildings cost nothing) plus
  `TREASURY_FLOOR` and `ANARCHY_BILL_MARGIN`. Charging the buildings too gave bills of
  192 to 475 gold, more than most treasuries held. E15 saves towards the bill while the
  switch is wanted, but E7 and E9 do not count the saving as a need, so a defence or a
  planned strike is not starved for a revolution (the `sonata-buildup-siege` seed-99
  force went out a Swordsman short while the fund held the gold).

Wave 14 (the Despotism trap again: in 11 of the 24 wave-13 games Sonata never left
Despotism). Measured at every review of those games, three things said no. The gain
the view showed for Monarchy was thin, 0 to 10% of `V` (Sonata keeps two to three times
the classic seats' units per city, free under Despotism's four a town, and Monarchy's
support takes much of the gain back), and over 60 turns it did not repay a six- or
seven-turn anarchy, nor on a war footing after a lost war. The bill was never in hand:
anarchy charges every unit a gold for six to eight turns with no tax, and the bill came
to 95 to 650 gold against treasuries of 25 to 300; the fund, recomputed each turn, came
and went. And in two games (seeds 13 and 99) Monarchy was never researched: its gain of 0
to 4, times `GOVERNMENT_TECH_FACTOR`, weighed less than the military leans. So:

- The gain counts over the **turns left in the game** (`SeatView::turn_limit` less the
  turn, at least `HORIZON_MIN`), not a fixed horizon: a government kept to the end serves
  all of them. Leaving Despotism asks no `GOV_MIN_GAIN`, only a gain above zero that repays
  the anarchy: the estimate holds today's tiles and units, and both Despotism's tile
  penalty and Monarchy's support (more free units in larger cities) move Monarchy's way as
  the cities grow. `GOV_MIN_GAIN` still guards every other switch, and `GOV_COMMIT_TURNS`
  and the overthrow memory still guard against flip-flops (Despotism is never chosen
  again).
- In Despotism, E16 values an advance allowing a government with any gain at least
  `DESPOTISM_EXIT_TECH_VALUE`.
- `WAR_ANARCHY_FACTOR` applies at war with a nation, not on E8's war footing; and no
  revolution starts at a **critical moment**: while an enemy at war with us (barbarians
  included) could reach a city holding fewer land defenders than E7 asks (the anarchy
  stops every hurry, Despotism's citizens included), or while a strike force wants at
  most `REVOLT_STRIKE_WANTED` more attackers (in `sonata-buildup-siege` a revolution at
  turn 78 left the all-but-built force unpaid and it never went out). A running campaign
  was a third critical moment at first; it blocked most reviews of seeds 42, 4 and 15
  and was dropped (the bill pays the campaign's units through the anarchy).
- While a revolution is wanted, E9 builds no peacetime strike attackers: each would add a
  gold to every turn of the bill.
- The anarchy is paid by **taxmen** as well as the treasury. Anarchy wastes every shield
  and all trade (its corruption class wastes everything, so Coinage makes nothing) but
  not a taxman's gold (`TAXMAN_GOLD`, 2). The bill is now

  ```
  bill = (anarchy_turns + ANARCHY_SPARE_TURNS) · max(0, unit_gold_anarchy
           − ANARCHY_TAXMAN_SHARE · taxmen_gold) + TREASURY_FLOOR + ANARCHY_BILL_MARGIN
  taxmen_gold = Σ cities TAXMAN_GOLD · min(workers − 1,
                  (food_surplus⁺ · T + food_stored) / (T · TAXMAN_FOOD))
  ```

  with `T` the bill's turns: each city keeps as many taxmen as its stored food and surplus
  carry through the anarchy. Through the anarchy E15 adds taxmen (below) and E10's guard
  keeps no margin.
- The revolution fund is the review's wanted government (E15 saves for it until the next
  review), not a test made afresh each turn.

### E11. Deals

Sonata both accepts and proposes deals, with any clause the game offers (gold,
technology, maps, contacts, Right of Passage, Mutual Protection, Military Alliance, Trade
Embargo, peace, vassalage). A deal's value to us:

```
value = Σ what we get − Σ what we give − RISK · (military value of what we give to a rival
        with attitude < 0)
```

- gold at face value; a technology we receive at `GET_TECH_SHARE` (1.5) times its research
  cost, the classic AI's own market rule, and one we give at `GIVE_TECH_SHARE` (25%) of it,
  since we keep it, or at its full cost to a rival we lead (owner-approved 2026-12-13: at
  full cost Sonata refused every swap and the classic AI turned on it; at 1× it refused every
  purchase);
  a map by the tiles it reveals; a city by E4;
- Right of Passage and Mutual Protection by the attitude (E12) and threat (E7) involved;
- an alliance by the war it joins (E13 desire for that war);
- peace by E13.

Accept when `value ≥ DEAL_MARGIN · Σ what we give`. Propose, at each review, the best
deal to each rival met whose value to us is at least that margin and that we expect the
rival to accept (its attitude toward us is not hostile). The game's own limits apply (an
embassy, the advance needed for a clause, the cooldown after asking a person), and nothing
else.

### E12. Attitude ("how the AI feels")

Owner decision (2026-12-12): Sonata starts and ends wars and makes deals on its own,
by how it feels about each rival. Nothing restricts it beyond the game's rules and the fog,
which bind a person too.

Attitude toward each rival r, from −100 to +100, saved in memory and updated every turn:

```
att_r ← clamp(att_r · ATT_DECAY + Σ events this turn, −100, +100)
```

| Event (seen by our seat) | Change |
| --- | --- |
| r declared war on us | −40 |
| r broke a pact or deal with us | −30 |
| r took one of our cities | −25 |
| r's military units inside our borders without Right of Passage | −1 per unit per turn, at most −5 |
| r's border took tiles from ours | −1 per tile |
| r refused our proposal | −2 |
| a deal with r completed | +5 |
| r gave us a gift | + gold value / 10, at most +15 |
| r is at war with someone we are at war with | +2 per turn, at most +10 per war |
| a turn at peace with r | +0.2 |

`ATT_DECAY` pulls attitude back toward 0, so grudges fade unless renewed. The events are the
ones a person in the seat is told about; nothing hidden enters.

### E13. War and peace

For each rival r, at each review (and at once when r declares war on us):

```
desire_r = OPP_WEIGHT · opportunity_r  −  att_eff_r / ATT_SCALE  +  temperament
           −  WARS_WEIGHT · other_wars_r  −  WEARINESS_WEIGHT · weariness
           −  pact_cost_r  −  losing_r  −  WAR_LENGTH_WEIGHT · min(war_turns_r / WAR_LENGTH_TURNS, 1)

losing_r  = LOSING_WEIGHT · (max(0, 1 − M_r) + CITY_LOSS_SHARE · cities_lost_to_r_this_war
                           + PRESSURE_SHARE · pressure_r)          (pressure: wave 8A, at war)

pressure_r = clamp(theirs / max(ours, 1) − 1, 0, PRESSURE_CAP)
             theirs = Σ attack · hp of r's land soldiers in sight within PRESSURE_RADIUS of our cities
             ours   = Σ defence · hp of our land soldiers within PRESSURE_RADIUS of our cities

att_eff_r = att_r − ATT_AGGRESSION · aggression_r   if r is our neighbor (E14), else att_r

opportunity_r = (best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)
```

- `temperament` is `MILITARISTIC_TEMPER` for a civilization with the verified
  `militaristic` trait, else 0 (no trait is inferred from a name).
- `pact_cost_r` is `PACT_COST` if declaring would break a pact or deal with r (Civ III
  reputation: every civilization in contact remembers), else 0.
- `other_wars_r` counts our wars with civilizations other than r, so the war with r does
  not argue for its own end the moment it starts. Wave 8C: a rival at peace that took a
  city from us in a war still remembered (`lost_in_war`, E8), or that we are warned prepares
  war on us, counts as a war too. In seed 31 Sonata declared on Japan the turn after a
  peace with India, which had attacked it twice in 25 turns; India came back within seven
  turns and took its capital.
- `weariness` is the share of our cities with war-weariness unhappiness.
- `att_eff_r` is computed for this equation only; the stored `att_r` (E12) is not changed
  by it.
- `losing_r` (owner-approved 2026-12-13) lets a losing Sonata seek peace even while it
  holds a grudge, and holds back a declaration while it is the weaker side. The war-length
  term re-decides a long stalemate towards peace.
- Anger alone may start a war (owner-approved 2026-12-13): with no worthwhile target,
  `opportunity_r` is 0, yet a low enough attitude still lifts `desire_r` past
  `DECLARE_AT` when Sonata is not the weaker side.

**Declare war** on r when `desire_r > DECLARE_AT`, we are at peace with r, and that peace is
at least `PEACE_HOLD_TURNS` (20) old (owner-approved 2026-12-13).
**Seek peace** with r (propose it, and accept it if offered) when `desire_r < PEACE_AT`
while at war. `DECLARE_AT > PEACE_AT`, so a war is not started and ended over a small
change. A war r started lowers `att_r` sharply, so Sonata fights back rather than
making peace at once, unless losing badly drives `M_r` and `opportunity_r` down.

Wave 8A, a war going badly (seed 17: Rome declared war on turn 136, Sonata lost five
cities and first asked for peace on turn 193):

- **Every lost city counts.** A city lost while at war is put down to the rival the seat
  knows took it, or, when the city was razed (a size-1 city is) or taken out of sight,
  where the fog still shows the old owner, to the strongest rival we are at war with.
  Before, those losses went to no one, so `cities_lost_to_r_this_war` stayed 0 and desire
  never fell below `PEACE_AT` in seed 17.
- **Pressure.** `pressure_r` counts the enemy army standing at our cities against our
  defenders there, so a war turns towards peace before the cities fall, not after.
- **Asking again, and paying.** A refused proposal is asked again at the next review
  (`ASK_COOLDOWN_TURNS`, 8). When the rival refuses a bare peace, the same proposal is
  made with tribute: `min((PEACE_AT − desire_r) · PEACE_GOLD / (1 + DEAL_MARGIN),
  TRIBUTE_TREASURY_SHARE · treasury)`, nothing below `MIN_TRIBUTE`; the worse the war, the
  more the peace is worth to us, but never more than half the treasury, which the next
  defenders need.
- No ban stops Sonata declaring or accepting: the judgement is in the terms.

Mutual Protection and alliance obligations are the game's: a forced declaration happens
whatever desire says.

### E14. Reading rivals by their traits

Owner decision (2026-12-12): Sonata uses each rival's civilization traits to
predict how it may act. A person knows a civilization's traits once they meet it (the
Civilopedia lists them), so this is fair. Only the verified traits in the civilization
data count; none is inferred from a name.

For each rival r met, Sonata keeps four expectations from 0 to 1, saved in memory:
**aggression**, **expansion**, **trade** and **sea power**. Each starts from a prior set by
r's traits:

| Trait | Raises |
| --- | --- |
| Militaristic | aggression +0.25 |
| Expansionist | expansion +0.3, aggression +0.05 |
| Commercial | trade +0.3 |
| Scientific | trade +0.15 (values technology deals) |
| Seafaring | sea power +0.35, expansion +0.1 |
| Religious | aggression −0.05 (cheap temples ease its unrest, so it can stay peaceful longer) |
| Agricultural, Industrious | expansion +0.1 |

The prior is `0.3 + Σ the trait changes`, clamped to 0..1. It is a starting guess, then
corrected by what r is seen to do. At each review:

```
expectation ← (1 − LEARN) · expectation + LEARN · observed
```

where `observed` for this review is:

- aggression: 1 if r declared a war or took a city we know of, 0 if it made peace or
  stayed at peace with everyone it knows, otherwise unchanged;
- expansion: r's new cities seen this review divided by `EXPANSION_NORM`, capped at 1;
- trade: the share of our proposals r accepted, if we made any;
- sea power: r's warships and transports seen this review divided by `SEA_NORM`, capped at 1.

The expectations feed the other equations:

- **E7 threat**: a seen enemy unit counts `1 + THREAT_AGGRESSION · aggression_r` times, and
  a coastal city counts rivals' sea power when no warships are in sight.
- **E8 posture**: an aggressive neighbor within `HOLD_DISTANCE` raises `MIN_GARRISON` by
  one on the cities nearest it.
- **E11 deals**: a deal is proposed only when r is expected to accept, with
  `P_accept` rising with trade; a technology deal is offered first to a high-trade rival.
- **E13 war**: a neighbor's expected aggression lowers its effective attitude
  `att_eff_r` by `ATT_AGGRESSION · aggression_r` (we expect trouble). This is an offset
  inside E13, never subtracted from the stored `att_r`. A rival with high expansion that is
  racing us for land raises its `opportunity_r`.

### E15. Rates, happiness and specialists

Every turn, before production choices:

1. **Luxury**: the smallest luxury share (in the game's rate steps, within the government's
   maximum) that leaves no city in disorder, by the view's mood forecast.
2. **Tax**: the smallest share that keeps

   ```
   income − upkeep ≥ (RESERVE_TURNS · upkeep − treasury) / RESERVE_REFILL_TURNS
   ```

   so the treasury holds `RESERVE_TURNS` of upkeep, refilled over `RESERVE_REFILL_TURNS`;
   plus any gold a plan has asked for (a rush to answer E7).
   Wave 8C: the reserve is refilled only above `SCIENCE_FLOOR` (40%): when that tax would
   leave less science, the tax stops at the floor as long as the treasury can pay the loss
   at the floor for `DEFICIT_COVER_TURNS` and keep `RUSH_RESERVE_GOLD`. In the wave-8
   games the reserve (ten turns of an upkeep that doubled under Monarchy's smaller free
   support) held science at 0 to 10% for 50 to 90 turns in seeds 5, 7 and 31 while 300 to
   450 gold sat idle, and their Spearmen met Legionaries and Medieval Infantry.
3. **Science**: the rest.

Sent as `SetRates` only when it changes. A city still in disorder at the luxury cap turns
worked tiles into entertainers (`Specialist`), the lowest-value tile by E3's tile weights
first, until it is orderly; the next turn it tries to work them again. Otherwise the game's
own citizen arrangement stands (the city governor is closed to agents), and taxmen and
scientists are used only in a city at its size limit with tiles it cannot use. A city in
disorder two turns running raises happiness in E9 for that city and is a Recover trigger
(E8).

Wave 7B: the agent's own rearrangement (a citizen moved from its worst worked tile to the
best free one) weighs food `ARRANGE_STARVING_FOOD` while the city starves, and a city at its
size limit may give up food for shields only down to no surplus, never below it: cities at 6
without an Aqueduct were starving back to 5.

Wave 14 (anarchy): taxmen pay the units' gold. Each turn every taxman goes back to work
first; in anarchy, the units' gold the treasury cannot carry for the rest of the expected
anarchy and `ANARCHY_SPARE_TURNS` more (keeping `TREASURY_FLOOR` and `GUARD_MARGIN`) is
made by taxmen, a citizen at a time city by city, each city only while its stored food
lasts that long at the lower surplus. The treasury guard then keeps no margin (the
forecast has no tax to misjudge; with the margin it disbanded 12 of 23 units in a staged
anarchy), and the gold forecast charges no building upkeep in anarchy and counts the
taxmen's gold. The residual learns nothing in anarchy.

Wave 13 (food floor): before that rearrangement, a city below its size limit making less
than `GROW_FOOD_FLOOR` (2) food a turn, and not starving, trades its least-fed worked
tile for the best-fed free tile of its own (each by food, then E3's tile score) when that
gains food and leaves the city at least one shield of surplus; the usual rearrangement
waits for the next turn. In the wave-12 games Sonata's cities of size 4 or less made 1.0
to 1.2 food a turn against 1.5 to 2.0 for the classic seats' cities, a fifth of them none:
the game's arrangement and E15's weights took a mined hill or a forest over grassland.

### E16. Research

```
r(t) = ( Σ_unlocked posture_weight(category) · value(item) + goal_bonus(t) ) / tech_cost(t)
```

- `unlocked` are the buildings, units, governments and wonders t makes available, valued as
  in E9 (a unit by the plans that would use it, a government by E10's `V_g − V_now`).
- **Governments** (wave 8A). A government is worth `GOVERNMENT_TECH_FACTOR` times its gain
  in E10's `V`, measured by the view for our cities now (`government_estimate` works for
  a government not yet known), not a stand-in table (which rated Republic 60% above
  Despotism where its unit gold left it below). A building counts only the cities we have
  and their present needs; a government lifts every city for the rest of the game, the
  later ones too. A goal that allows a better government may lie `GOVERNMENT_GOAL_DEPTH`
  advances away, and replaces a held goal that does not. A hard "government first" goal
  was tried and dropped: research held a Republic goal for about 100 turns while the
  defence ladder waited (cities lost rose from 13 to 30 in the 12 games).
- Defence (waves 5B, 6B): the next advance up the defence ladder past our best defender is
  worth `DEFENCE_TECH_VALUE` while a rival menaces us (`DEFENCE_TECH_CALM_SHARE` of it
  otherwise, `OUTCLASSED_TECH_FACTOR` times it while outclassed, E7), Masonry
  `WALLS_TECH_VALUE` alike, and an advance the met rivals know `CATCH_UP_VALUE` times the
  share of them that know it.
- At each review the strategy layer picks one goal advance (the best `r` within
  `GOAL_DEPTH` prerequisites); `goal_bonus` gives each missing prerequisite on its path
  `goal value / path length`.
- **Siege lean** (wave 6A, owner decision 2026-12-13). While a campaign or strike target
  exists and no better government is left to research, the next advance up the siege
  ladder (read from the unit rules: Mathematics for the Catapult first) past our best siege
  unit is worth `SIEGE_TECH_VALUE`, bounded like the wave 4A attack lean.
- **Leans under any government** (wave 7A). The attack lean (`STRIKE_TECH_VALUE`, the next
  attacker up the attack ladder past our best) applies while any campaign or strike target
  exists, not only to an outmatched strike force, and neither lean waits for the last
  better government: while one is still to research, each keeps `LEAN_GOVERNMENT_SHARE`
  of its value. Only the next step up each ladder counts, so the leans stay bounded.
- `ChooseResearch` is answered with the best `r(t)`; the Scientific free advance and
  Philosophy's free advance with the best `r(t)` among the choices offered.

### E17. Exploration

An **Explore** plan holds `EXPLORERS` units (the first warrior or scout, later a ship)
while the seat knows frontier tiles (known tiles next to unknown ones) it can reach.
Each turn the explorer heads for

```
best frontier tile = argmax  (unknown tiles it would reveal + HUT_BONUS · hut) / (1 + travel turns)
```

stopping short of rival borders it may not enter in peace. The plan ends when no frontier
is reachable; the unit returns to the reserve or a garrison. Explorers count as assigned.
The first rival met, the first coast found and the first hut are also logged for the
harness.

### E18. Bombardment and air missions

Units that strike without risking themselves (catapults, cannons, artillery, ships with
bombard, aircraft) are valued by expected damage:

```
value_shot = E[hp removed] · (target cost / target max hp)     E[hp removed] from the view's bombard odds
```

- In a siege, every bombard unit in range fires at the city before any assault, at the
  defender the assault will meet first. Siege units (land bombard units that cannot take
  a city) join campaigns and strike forces: E5's walk lowers each defender's hp by their
  expected damage first, and they march with an escort (the force's best defender).
- **Walls** (wave 6A). In a town (size up to `TOWN_MAX_SIZE`) Walls stand in front of
  every land bombard run until they fall (the game's `city_bombard_fortification`): each
  run aims at them and a shot hits with `bombard / (bombard + WALLS_BOMBARD_DEFENCE)`, one
  hit bringing them down. E5's walk tracks the chance they still stand after each run; a
  run that finds them down falls on the units (`CITY_UNIT_SHOT_SHARE` of its shots, shared
  evenly). `K` is the walk with the Walls fallen (and the units' expected damage) weighed
  against the walk with them standing. Wave 7A: the siege waits beside the city while the
  Walls stand, so the chance they have fallen counts `SIEGE_WALL_ROUNDS` rounds of runs
  (fallen Walls stay down), and only the last round's shots that find them down soften the
  units (a defender's hit points come back between rounds).
- **Gun rally** (wave 7A). Siege units cannot always walk where the attackers stand (a
  Catapult cannot cross some terrain the march leader crossed). While any gun lags, the
  siege picks the tile beside the target that every lagging gun can reach (preferring the
  one where most of the force already stands, then the planned assault tile, then the
  fewest turns for the slowest gun), sends a guard there and escorts the guns to it; in the 12-seed games
  guns had stood a few tiles off with no path while the attackers waited beside the city.
- **Small cities** (wave 6A). Runs fall on a city's units only where no shot can cost the
  prize: from size `BOMBARD_MIN_CITY_SIZE` up, and in a city of one, which the game never
  takes a citizen from by bombardment. A city of two is bombarded only for its Walls.
- **What to build** (wave 6A, owner decision 2026-12-13). The units a target still needs
  are chosen by shield cost, not by count: the cheapest mix of attackers (at most the
  build cap) and siege units (at most `MAX_SIEGE_BUILD`) that reaches the launch margin,
  a siege unit charged `SIEGE_COST_SHARE` of its shields because it is not spent by its
  shots and serves again. Per unit an extra attacker always beats a Catapult; per shield
  against Walls the Catapult wins. The game's per-shot odds are kept as its rules.
- Outside a siege, a bombard unit fires at a seen enemy unit in range when `value_shot` is
  positive and the unit is not left exposed (no enemy that could kill it can reach it next
  turn, by E7's reach).
- **Aircraft** (wave 8B, `air.rs`). Fixed-wing aircraft are base-only and fly one
  mission a turn (AGENTS.md aircraft exception). Their missions run once a turn, before the
  campaigns are reviewed, so a recon flight's sight reaches E5's launch and E6's abort, and
  strikes land before the siege's guns and assault:
  1. *Air superiority.* While a live air threat exists (an enemy aircraft in sight, or a raid
     on us by a nation at war within `AIR_RAID_TURNS`), each threatened place gets
     `CAP_PER_PLACE` fighters, the most valuable place first: a city bombed within
     `AIR_RAID_TURNS`, in an enemy aircraft's operational range, or within `HOLD_DISTANCE`
     of a raider's city (worth `K_SIZE · size`), and a campaign force in the field (worth
     its units' `V_self`). The nearest free fighter whose cover (half its operational
     range) reaches the place flies `AirSuperiority`, after a `Rebase` to the guarded base
     nearest the place when its own base is too far. A fighter already covering the place
     is left on its standing order.
  2. *Recon.* A campaign target or the strike force's target out of sight is worth
     `RECON_TARGET_VALUE`, an enemy city at war within `HOLD_DISTANCE` of ours out of sight
     `RECON_FRONT_VALUE`. Each is flown over by the aircraft in range whose best strike's
     expected value is lowest and below that worth (a fighter before a bomber).
  3. *Strikes*, the best expected value first, until none is positive:
     ```
     EV = P_through · value − P_lost · V_self(aircraft)
     ```
     `value` is E18's `value_shot` summed over the units the run can hit, weighted:
     `CAMPAIGN_STRIKE_WEIGHT` for a campaign target in its siege or with a member within
     `STRIKE_IMMINENT_STEPS`; `SOFTEN_STRIKE_WEIGHT` for the Walls of another enemy city at war
     within `HOLD_DISTANCE` of ours (they stay down and E5's launch reads them, so bombers
     prepare a campaign; its units are left alone, as they heal before any assault and a
     garrison bombed away leaves an empty city E5 does not trust from afar); `THREAT_STRIKE_WEIGHT` for units in the field
     that can reach our cities or a campaign force within `THREAT_TURNS` (their moves ×
     `THREAT_TURNS` tiles); `OPPORTUNITY_STRIKE_WEIGHT` for other enemy units at war in
     reach. While a town's Walls take the shots, a city run is worth the chance it knocks
     them down (`bombard / (bombard + WALLS_BOMBARD_DEFENCE)` per shot) ×
     `WALLS_STRIKE_VALUE`; a city of two is never bombed for its units (E18's small-city
     rule). `P_through` and `P_lost` follow the run through the game's defences as the seat
     sees them: each enemy fighter in sight whose cover reaches the tile detects it with
     `CAP_DETECT_CHANCE` (stealth `CAP_DETECT_STEALTH_CHANCE`), aborting it and winning the
     dogfight by the view's combat odds; a SAM Battery the seat suspects fires with
     `SAM_FIRE_CHANCE`, aborting it and killing with `SAM_POWER / (SAM_POWER + defence)`;
     then up to `AA_SHOOTERS` anti-air units on the tile each kill with
     `air_defence / (air_defence + AA_DEFENCE_FACTOR · defence)`. The game shows no SAM
     Battery on the map: a bomber lost over a city with no anti-air unit or fighter in sight
     marks the city as a suspect in memory for `SAM_MEMORY_TURNS`.
  4. *Rebase.* Aircraft left without a mission whose base is beyond operational range of the
     front (the target of the campaign nearest its assault, else the strike force's target,
     else the enemy city at war nearest our cities; none at peace) rebase to the guarded base
     nearest it, when that is nearer. A guarded base holds one of our land defenders or is
     our carrier: aircraft in a base an enemy walks into are lost.

  A siege also calls the strikes for its target with any aircraft still holding a mission
  (most flew already).

  *Building them* (E9). While bombers have a use (a campaign runs, the posture is War, or we
  are at war with a nation whose city we know), a city no seen enemy can reach builds the
  bomber with the most `bombard × rate of fire` (the cheaper on a tie), one at a time across
  the empire, at most one per `CITIES_PER_AIRCRAFT` cities up to `MAX_STRIKE_AIRCRAFT`, and
  only when its shield surplus finishes it within `AIR_BUILD_TURNS`. This comes after E5's
  campaign demand.

  *Counter-air* (E9, AGENTS.md: observable threats only). A city air superiority would
  cover (bombed lately, in an enemy aircraft's range, or near a raider) builds, after its
  first defender: a SAM Battery once it has been bombed, then an anti-air unit (Flak,
  Mobile SAM) to stand in it, then fighters (one per such city, at most `MAX_CAP_FIGHTERS`,
  within `AIR_BUILD_TURNS`).

  Not yet: precision bombing (Stealth aircraft with Smart Weapons), missiles, helicopters,
  carriers as a target of rebasing chosen for their own sake, counting aircraft in E5's
  launch walk (their effect reaches it through the seen defenders' hit points and fallen
  Walls), and an air-raid term in E7's threat.

### E19. Wounded units

A unit below `HEAL_AT` of its max hp that is not needed this turn (no attack with
`EV > 0`, not a city's last defender) heals: in place if it is in a city, fortress or
behind the front, otherwise it moves to the nearest such place. It keeps its assignment
with a "healing" status and rejoins when it reaches `HEAL_DONE`. Campaign strength and `K`
count only units present and not healing.

### Planning ahead in campaigns

Besides E3's site tie-breaks, imagined games test a siege before it is committed. When a
campaign reaches its siege phase, the tactics layer compares two options, each played in
`SIEGE_SAMPLES` copies of an imagined game:

- **Attack now**: our bombardment and assault in the planned order, then the rival's
  replies through `apply_as` (each rival unit that can reach our stack attacks it with its
  best odds), all in the current imagined turn.
- **Wait one turn**: our bombardment only, then the rival's replies through `apply_as`;
  then **one imagined turn is advanced**, so our units heal, reinforcements get fresh
  movement to arrive and bombard units fire again; then our bombardment and assault, and
  the rival's replies once more. (Rivals are inert in an imagined game, so their replies
  are always played through `apply_as`.)

It keeps the option with the higher average of `city value captured + rival cost destroyed
− our cost lost`. Wave 9: the on/off comparison found it neutral in the full games but
needed in `sonata-strike-force`, so it stays on (`SIEGE_IMAGINING`; see the wave 9 owner
decision). Switched off, or when the seat cannot imagine, a siege assaults whenever E2
passes.

**Budget.** A siege takes `2 · SIEGE_SAMPLES` games and `SIEGE_SAMPLES` imagined turns (only
the wait branch advances). At `SIEGES_IMAGINED` = 2 that is 12 of the 32 games and 6 of the
10 turns. A site tie-break takes 2 games and `2 · SITE_IMAGINE_TURNS` turns, so sieges go
first: a tie-break runs only if the turns it needs are still left that turn; otherwise the
site with the higher E3 score is taken. The `--no-imagine` comparison covers both uses.

Wave 9: settlers choose their sites before the campaigns run, so at the start of each turn
Sonata keeps back `SIEGE_SAMPLES` turns and `2 · SIEGE_SAMPLES` games for each campaign
marching or at its siege (a march can reach the siege that turn), up to `SIEGES_IMAGINED`;
once the campaigns have run, what the sieges took replaces the reserve. A tie-break gets
what is left: the full `2 · SITE_IMAGINE_TURNS` only when no siege is in reach, otherwise
`SITE_IMAGINE_MIN_TURNS` or more per site (one siege in reach leaves 3 turns a site, two
leave 2). The ledger lives in the turn's memory and is not saved. With the tie-break
switched off since wave 9, only the sieges imagine.

### E20. Amphibious campaigns (wave 10)

A rival city our land does not reach, or reaches only in `SEA_SHORTCUT_ETA` turns or more,
is also appraised by sea (`naval.rs`). The plan is E5's, with the sea in the middle:

- **Route.** The sea is the water the seat knows. A route keeps to the tiles every ship
  of the fleet may end a turn on without the risk of being lost at sea (`sea_safety`:
  Sea after Astronomy or the Great Lighthouse, Ocean after Navigation or Magnetism; Coast
  and Lake always), and passes through our cities as harbours, never through seen
  foreign units. Ships never sail rivers, as the game's move rules already ensure. Before
  Astronomy a Galley therefore hugs the coast, and no voyage gambles on a sinking roll.
- **Landing.** A land tile beside the target with no city and no seen foreign unit, with a
  reachable anchorage beside it. Chosen by the fewest
  `LANDING_ENEMY_WEIGHT · seen enemy units beside it + turns at sea`, then the better
  terrain defence, then an anchorage beside the target (so the fleet sees the city before
  the force lands).
- **Target.** For each of the `TARGET_TRIES` nearest such cities, from each of our
  `PORT_TRIES` nearest ports. The force is the land military on the port's landmass that
  our transports carry, at most their capacity and `MAX_FLEET_CARGO`, attackers first
  (`fit`). `ETA = max(muster of the units, of the ships) + voyage turns + 1`. `K` and the
  defenders are E5's. The voyage's **risk** is the chance a seen enemy warship within its
  moves plus `SHIP_DANGER_REACH` of the route sinks our best defending ship (each warship's
  E1 `p_win` against it, combined as independent chances). The score is E5's times
  `1 − risk`. A target launches when it has transports, a unit that can take the city,
  `K ≥ UNSEEN_MARGIN · defenders` and `risk ≤ VOYAGE_MAX_RISK`.
- **Escort.** Once a rival at war with us has shown ships (E14's ship count) or an enemy
  warship is in sight, the fleet takes up to `MAX_FLEET_ESCORTS` of our warships that
  reach the port and may sail the route, the best defenders first. Escorts sail in the
  transports' stack, so an attacker meets the escort first.
- **Demand (E9).** A target the transports cannot carry, or that wants an escort it lacks,
  asks the cities for transports (the force's shortfall over their capacity, at most
  `NAVAL_MAX_BUILD`) and one escort, within the same affordability as campaign attackers,
  only while posture is War and the city is not threatened. Ships are asked for only for
  the live demand of an amphibious target.
- **Phases.** Muster (the force gathers in the port and the ships sail there), Sail (the
  force boards; the fleet waits in port while the route's risk exceeds `VOYAGE_MAX_RISK`,
  else sails at the pace of its slowest transport to the anchorage), then the landing: the
  force steps ashore and the land campaign's March and Siege take over, while the fleet
  waits at the anchorage. Units aboard do not heal there and are never recalled home by E7.
- **Abort at sea (E6).** Besides E6's checks, an amphibious campaign at sea turns back
  when the chance of losing a ship where the fleet stands passes `FLEET_ABORT_RISK`, or
  when the target, once in sight (at the latest from the anchorage), shows defenders the
  force cannot take: `K < AMPHIBIOUS_HOLD_SHARE · defenders` (no reinforcement can join
  across the sea, so it does not hold at `CAMPAIGN_HOLD_SHARE`).
- **Home.** When the campaign ends (taken, aborted or expired), units in one of our cities
  or on land holding one (a city just taken) walk home. The fleet waits up to
  `GATHER_WAIT` turns for the rest to board, brings them to the port (or our nearest city
  it reaches, if the port fell), unloads and releases ships and units to the reserve;
  after `RETURN_MAX_TURNS` it is released wherever it is. While a voyage holds them, its
  ships and units are assigned to no plan (`Role::Campaign` with plan 0), so no other layer
  moves them and no plan expiry applies.

Not done: E7 does not yet treat seen enemy transports near our coast as a threat to the
cities they could land beside; ships stand guard only as before.

## Faults designed out

| Classic fault | Design answer |
| --- | --- |
| War plans that never expire | Every campaign has an expiry (E6); posture and every war are re-decided at each review (E8, E13) |
| Government flip-flops | Switches only at reviews, must repay anarchy (E10), then commit `GOV_COMMIT_TURNS` |
| Armies with no job | Every military unit is assigned (garrison, escort, explore, campaign, reserve); the turn ends with a check, and an unassigned unit is traced as a fault |

## View additions

Each is added to `SeatView` only when the step that needs it starts, with a test that it
gives nothing hidden from the seat.

- **Combat powers**: attack power of our unit against a tile, and defence power of a seen
  unit there against it, computed by the game's own modifier code so the agent does not
  duplicate it. A person can work these out from known stats and terrain; modifiers the
  seat cannot see (unseen buildings) use what the seat knows.
- **Bombard odds**: expected hp removed by our bombard unit or aircraft against a seen
  target, from the same code.
- **Known tiles**: the map's size and wrap (public in Civ III) and an iterator over the
  tiles the seat knows; today only point lookups (`tile(x, y)`) exist.
- **Diplomatic events**: a per-seat feed of what the seat was told this turn (war declared
  on us, and by whom; a pact or deal broken; a deal completed; a gift; a proposal refused;
  a forced declaration under Mutual Protection, marked as such). E12 reads it instead of
  inferring events from state differences.
- **Mood forecast**: each own city's content, unhappy and disorder state at given rates
  (E15).
- **Tile yields**: food, shields, trade of a seen tile, now and with each improvement.
- **Reach**: own and seen units' travel turns to a tile (`move_path` today gives a path,
  not turns).
- **City details**: food box and surplus, shield surplus, happiness, buildings, worked
  tiles and specialists.
- **Diplomacy**: pacts, wars and treaties the seat is party to; rivals it has met.
- **Rivals' civilizations**: the civilization and verified traits of each rival met
  (public knowledge in Civ III), and wars and peace between met rivals as the seat is told.
- **Government estimates**: the seat's empire yields under each available government;
  (wave 8A) under any one government, Anarchy and those not yet known included
  (`government_estimate`), the units' gold beyond a government's free support
  (`unit_gold_under`), and the anarchy's expected length (`expected_anarchy_turns`);
  (wave 14) the game's last turn (`turn_limit`, shown to a person on the standings).
  All are computed from the seat's own cities, units and the public rules.
- **City Walls** (wave 6A): whether a known rival city has Walls, as the walls drawn on
  the map show them: live while the city is in sight, otherwise as last seen
  (`SeenCity::walls`).
- **Air rules and the air war** (wave 8B): `UnitKind::air_stats` (whether it is a
  fixed-wing aircraft, its operational and rebase ranges, whether it flies air superiority,
  stealth, anti-air defence, whether it counters aircraft: the Civilopedia's PRTO values);
  `SeatView::air_bases` (where an own aircraft could rebase, read from the seat's cities,
  carriers and known airfields, never the real map), `on_air_superiority` (an own fighter's
  standing order), `air_raids` (the last turn each nation raided the seat or met its
  fighters) and `city_bombed_turn` (an own city's last bombing). A leak test checks that a
  hidden unit on a known airfield leaves `air_bases` unchanged.
- **Transports** (wave 10): `SeatView::transport_of` (the ship an own unit is aboard),
  `cargo` (the units aboard an own ship), `sea_safety` (for an own unit kind, whether it may
  end a turn on Sea and on Ocean without the risk of being lost, from the seat's own
  advances and wonders) and the public `UnitKind::transport_capacity` and `can_carry`
  (Civilopedia values). Leak tests check that a rival's ship shows no cargo and that safety
  follows only the seat's own advances.
- **Unit rules** (wave 5A): what the Civilopedia shows of a unit kind: bombard strength,
  bombard range and rate of fire (`UnitStats`, `UnitKind::can_bombard`), whether it can
  take a city, whether any civilization may build it, and the advance that unlocks it,
  all read from the unit rules.

## Evaluation

Owner decision (2026-12-12): the aim is that the game is played well, not that the classic
AI is beaten. "Played well" is judged by checks on Sonata's own play, in two kinds
of run.

### Focused scenarios

Registered headless scenarios (`crates/civcraft-scenarios`), each a staged situation with
pass/fail checks, run at seeds 42, 7 and 99. One per behavior, added with the step that
builds it:

| Scenario | Passes when |
| --- | --- |
| `sonata-settle` | Settlers found cities on the best sites by E3, none idle for more than 2 turns |
| `sonata-site-imagine` (wave 9) | Two oases tie under E3, the west one ahead on Incense a new city does not work. With the tie-break on, it plays both and the settler founds on the east one, whose Cattle it works at once; with it off (the default since wave 9) or with `--no-imagine`, the settler founds on E3's west site |
| `sonata-settler-war` (wave 12) | A settler walking in peace to a site on a strip of land that ends at a rival city stops when that rival declares war (every site is then on the front, and none is left): it never walks further east and founds nothing there |
| `sonata-defend` | A city facing a visible attack force gets the defenders E7 asks for before the force arrives |
| `sonata-campaign` | A force that can take a weak city musters, marches and takes it |
| `sonata-withdraw` | A campaign whose target is reinforced beyond its odds aborts and the units go home |
| `sonata-expiry` | A campaign that cannot reach its target ends at its expiry turn |
| `sonata-government` | No government change within `GOV_COMMIT_TURNS` of the last, and none that does not repay its anarchy |
| `sonata-explore` | An explorer uncovers the start continent's frontier and meets the rival placed on it |
| `sonata-disorder` | A city pushed into disorder is orderly the next turn through luxury or entertainers |
| `sonata-siege` | Bombard units soften the defender before the assault; the wounded heal before rejoining |
| `sonata-recover` | A seat in debt and disorder leaves Recover posture within `RECOVER_TURNS` with no repeated upkeep losses |
| `sonata-strike-force` (wave 7A) | A Spearman-rich seat at war builds Archers for a campaign, launches with at least two attackers and at most one other unit, and takes a defended town within 60 turns |
| `sonata-outclassed` (wave 6B) | Warned of a war by a neighbour whose Legionaries out-attack its Spearmen, Sonata researches Feudalism, walls and garrisons its border city before the war, and holds it |
| `sonata-air-strike` (wave 8B) | Two Bombers strike a walled town on Hills held by a fortified Spearman; the softened city draws a campaign of six Archers (which alone do not launch, `sonata-siege-control`) and falls |
| `sonata-air-cover` (wave 8B) | A rival Bomber raids Sonata's city each turn; a Fighter flies air superiority over it and intercepts a raid, and the city builds counter-air |
| `sonata-air-recon` (wave 8B) | A Fighter flies recon over an enemy city remembered empty and out of sight, and shows its two defenders |
| `sonata-sea-invasion` (wave 10) | With no ships, Sonata builds two Galleys for a city across a Coast channel, sails, lands beside it and takes it |
| `sonata-sea-escort` (wave 10) | With a rival Galley in sight of the port, the fleet sails with its Frigate on every turn at sea (or waits in port), losing no ship or soldier |
| `sonata-sea-abort` (wave 10) | The target is reinforced while the force is at sea; the campaign aborts before landing and the whole force comes home |
| `sonata-leave-despotism` (wave 8A) | A Sonata seat knowing Monarchy revolts from Despotism by turn 10 and, after 30 turns, has more citizens and stored food than an identical Sonata seat that does not know it |
| `sonata-sue-for-peace` (wave 8A) | A Sonata seat at war that loses a town asks for peace within two turns, none before, and offers tribute when the bare peace is refused |
| `sonata-home-guard` (wave 7B) | A front city with three enemy Archers beside it gains and keeps its defenders from the home reserve while a campaign launches from the rest |
| `sonata-anarchy-taxmen` (wave 14) | A Sonata seat knowing Monarchy, under Despotism with six size-4 cities, three Spearmen in each and 80 gold (the anarchy's whole unit upkeep would be about 200 by turn 13), revolts by turn 14, adopts Monarchy, puts taxmen to work in the anarchy and none after it, and loses no unit and no building or unit to upkeep |
| `sonata-thin-gain` (wave 14) | The cities of `sonata-anarchy-taxmen` without irrigation, a fourth Spearman in two of them and 300 gold: Monarchy's gain in `V` is about 1 in 74, under `GOV_MIN_GAIN` (as in the wave-13 games that never left Despotism); Sonata revolts by turn 10, adopts Monarchy and loses nothing to upkeep. Fails with the wave-13 test |
| `sonata-food-floor` (wave 13) | A size-2 city under Despotism working two forests, with free grassland and no food to spare, works the grassland within three turns, making at least `GROW_FOOD_FLOOR` food and a shield |

### Full games

12 seeds (42, 7, 99 and nine more fixed in the harness), Sonata in one seat and
classic AI in the others, 200 turns. In every game:

- **No structural faults.** No campaign past its expiry, no military unit unassigned at the
  end of a turn, no government flip-flop (the existing `government_flip_flop` and
  `government_revolution_repeats_current` analyzer findings stay empty).
- **Sound economy.** At most `MAX_UPKEEP_LOSSES` forced upkeep losses (sold buildings or
  disbanded units) in the game, no city in disorder more than 2 turns in a row, research
  never stalled for want of a choice.
- **It grows as well as the classic AI.** For every city held at least `GROWTH_TURNS`
  after its founding, take its size at that age. Sonata's average must be at least
  `(1 − GROWTH_TOLERANCE)` times the classic seats' average in the same game; cities whose
  land cannot feed them are left out on both sides, and the check passes when no classic
  city qualifies. It also keeps founding cities while E3 finds sites. (Owner decision,
  2026-12-13: a fixed "size 6 within 60 turns" was failed by the classic AI too, so growth
  is measured against it in the same game.)
- **It fights sensibly.** Every campaign ends in a capture or an orderly withdrawal, and no
  city is lost to a force it could see at least `THREAT_TURNS` ahead without first trying
  to defend it (E7).

Score, cities and technologies are reported beside the classic seats' for reference only;
no result against classic fails the run.

**How the last three are measured (wave 11).** Sonata reports the evidence itself, from
its own view and memory (`sonata/audit.rs`), and the `seats` analyzer turns it into the
figures the harness judges; the analyzer also sees the game's own city founding and city
ownership, so a city lost or founded is never taken from the agent's word.

- *Keeps founding cities* (`keeps_founding_cities`). At every strategy review Sonata reports
  the posture E8 chose, whether E3 finds a site (`good_site_remains` within E8's radius), the
  Settlers alive and in production, and how many cities out of a seen enemy's reach could
  build one now (`able`: E9's citizen rule, the city keeping its citizens by the time the
  Settler is built) (`expansion`). A review is *stalled* when E8 chose Expand, the review
  before it also chose Expand, at least one city could build a Settler at both reviews (so
  a city has had a whole review period, `REVIEW_TURNS`, in which it could have started
  one), Sonata has none alive or in production, and it founded no city since the earlier
  review. The check passes when no review in the game is
  stalled. Cities too small to spare the citizens do not stall it: Civ III's Settler costs
  citizens, and a young empire of size-1 cities cannot found faster than it grows. Expand is E8's statement
  that sites remain (or, from wave 11, that the opening's land is still being explored); a
  War or Recover posture suspends expansion by design (E8, and the wave 8C decision), so
  reviews in those postures are reported (sites left during a war) but not judged.
- *Campaigns end in a capture or an orderly withdrawal* (`campaigns_end_orderly`). Every
  `campaign_launched` must be matched by one end report (captured, aborted, expired, ended,
  dissolved) carrying the members alive at the end (`survivors`), or still be running before
  its expiry when the game ends; a campaign running past its expiry at the end is
  *dangling*, and an end report with no launch is a bookkeeping fault. A campaign that ends
  without a capture is a withdrawal when it brought units home: members alive at its end, or
  members E7 or the home guard took for another job while it ran (`campaign_released`). One
  that brought none home is *destroyed*; it is disorderly (*destroyed piecemeal*) when its
  losses (`campaign_losses`, read when memory is loaded each turn) came on two or more
  turns, so it stayed in the field while they mounted and E6's losses check never pulled it
  back. A force lost all in one turn had no turn in which to withdraw: it is counted, but
  does not fail. The check fails on any dangling, unmatched or piecemeal-destroyed campaign.
  `no_campaign_past_expiry` reads the same dangling count.
- *No city lost undefended* (`no_city_lost_undefended`). Each turn, for every own city a
  seen unit of a nation at war with us can reach within `THREAT_TURNS` (E7's
  `war_arrival`), Sonata reports its defenders standing, those assigned to it and on their
  way, what it builds, and `defended 1` when any of them is an attempt to defend it (a
  defender standing or on its way, or a defender or City Walls in production)
  (`city_threat`). A city lost (taken or destroyed, from the turn-end snapshots) was *seen
  coming* when the latest report about it came at most `THREAT_TURNS` turns before the loss,
  that is, the force was in E7's sight and reach on one of Sonata's turns before it struck.
  It was *defended* when any report of that run (reports no more than `THREAT_TURNS` apart)
  says `defended 1`. The check fails on any city seen coming and not defended. A city taken
  by a force that came out of the fog between two of Sonata's turns is not seen coming; the
  losses are listed for reference either way.

The harness also fails a game whose Sonata seat passed the 256-report limit in any turn
(`traces_complete`), since a dropped report could have been a fault; and for an agent that
makes no `expansion` report it lists the three checks above as "not judged", apart from the
checks that ran.

### Choosing an AI and replacing the classic one

Owner decision (2026-12-12): the owner picks which AI plays each seat when starting a game
or a headless run (`--seat-agent` today; the desktop choice is a later stage of the
interface spec). The classic AI stays until the owner judges Sonata's play
satisfactory and says so; no automatic test decides the switch. The checks above inform
that judgement. This replaces "until a new AI beats it consistently" in the interface spec
and `AGENTS.md`.

### Planning ahead earns its cost

Owner wish (interface spec): each use of imagined games stays only if it helps. The same
12 games run again with `--no-imagine`; an imagining use is kept if the runs with it pass
more of the checks above, or do as well with a higher score in at least
`IMAGINE_WIN_SHARE` of the paired games. Otherwise it is removed.

### Harness

A script runs the scenarios and the game matrix and prints one table of checks per game.
It is the first piece of work. It is `scripts/check-sonata.sh` (done); with `--imagine-pair`
it also prints the on/off comparison against `IMAGINE_WIN_SHARE`, ties and missing runs
counted as not won.

## Order of work

1. Harness (`scripts/check-sonata.sh` or a headless option) and the fault checks.
2. Skeleton: memory, layers, assignments; plays as well as `scripted`.
3. Economy: E3, E9, E15–E17 (rates, research, exploration), workers; the growth and
   economy checks pass in peaceful games.
4. Defense: E1, E7, E19.
5. Campaigns by land: E2, E4–E6, E8, E18 for bombard units; then aircraft missions.
6. Diplomacy and government: E10–E14.
7. Siege planning ahead, and tuning imagining against the on/off comparison.
8. Amphibious campaigns: transports, escort, landings (done, wave 10: E20).
9. The last three evaluation checks measured from the reports, and a guide for the next
   agent (done, wave 11).

Steps 1 to 9 are complete (2026-12-13).

Economy comes before campaigns, as the review recommended: campaigns stall in full games
without working production, workers and rates, and the staged scenarios test campaigns on
their own as soon as step 5 starts.

## Constants

All proposals, to tune against the harness and only with the owner.

| Constant | Proposal | Used in |
| --- | --- | --- |
| `REVIEW_TURNS` | 8 | Strategy |
| `MAX_PLANS` | 32 | Memory |
| `VETERAN_BONUS` | 25% of cost per rank | E2 |
| `ATTACK_MIN_ODDS` | 0.60 | E2 |
| `SIEGE_MIN_ODDS` | 0.40 | E2 |
| `ASSAULT_FLOOR_ODDS` | 0.15 | E5, E2 (wave 6A) |
| `ASSAULT_CAPTURE_ODDS` | 0.5 | E2 (wave 6A) |
| `SIEGE_COST_SHARE` | 0.5 | E18 (wave 6A) |
| `SIEGE_TECH_VALUE` | 10 | E16 (wave 6A) |
| `COMMITTED_FLOOR_ODDS` | 0.06 | E5, E6, E2 (wave 7A) |
| `SIEGE_WALL_ROUNDS` | 2 | E18 (wave 7A) |
| `LEAN_GOVERNMENT_SHARE` | 0.5 | E16 (wave 7A) |
| `DEMAND_STAGES` | 2 batches | E5, E9 (wave 7A) |
| `MARCH_GATHER_RADIUS` | 2 tiles | E5 (wave 7A) |
| `MIN_ASSUMED_DEFENDERS` | 2 | E5 (wave 7A) |
| `CAMPAIGN_HOLD_SHARE` | 0.6 | E6 (wave 7A) |
| `W_FOOD`, `W_SHIELD`, `W_TRADE` | 4, 2, 1 in the Ancient era; 2, 2, 1 after | E3 |
| `B_FRESH_WATER` | 6 | E3 |
| `B_COAST` | 4 | E3 |
| `B_RESOURCE` | 3 | E3 |
| `P_OVERLAP` | 2 per tile | E3 |
| `P_DISTANCE` | 0.5 per tile | E3 |
| `P_TRAVEL` | 1 per turn | E3 |
| `MIN_CITY_SPACING` | 3 tiles | E3 |
| `SITE_TIE_PERCENT` | 10% | E3 |
| `SITE_IMAGINE_TURNS` | 5 | E3 |
| `SITE_IMAGINE_MIN_TURNS` | 2 (wave 9) | E3 |
| `SITE_TIE_MIN_APART` | 2 tiles (wave 9) | E3 |
| `SITE_TIE_BREAK` | false (wave 9: switched off by the on/off comparison) | E3 |
| `SITE_MIN_SCORE` | 40 | E8 |
| `K_SIZE`, `K_WONDER`, `K_RESOURCE`, `K_CAPITAL` | 10, 40, 10, 50 | E4 |
| `ETA_SCALE` | 10 turns | E5 |
| `HOLD_DISTANCE`, `FAR_HOLD_FACTOR` | 8 tiles, 0.5 | E5 |
| `UNSEEN_MARGIN` | 1.3 | E5 |
| `GARRISON_PER_SIZE` | 4 | E5 |
| `STRENGTH_DECAY` | 0.95 per turn | E8 |
| `STRENGTH_PER_CITY` | the attack × hp of one defender of its era per city known | E8 |
| `RESERVE_TURNS` | 10 turns of upkeep | E15 |
| `RESERVE_REFILL_TURNS` | 10 | E15 |
| `GOAL_DEPTH` | 4 advances | E16 |
| `EXPLORERS` | 1 early, 1 per ocean once ships exist | E17 |
| `HUT_BONUS` | 10 | E17 |
| `HEAL_AT`, `HEAL_DONE` | 50%, 90% of max hp | E19 |
| `SIEGE_SAMPLES` | 3 copies per option | Siege planning |
| `SIEGES_IMAGINED` | 2 per turn | Siege planning |
| `SIEGE_IMAGINING` | true (wave 9) | Siege planning |
| `EXPIRY_SLACK` | 10 turns | E6 |
| `ABORT_LOSS_SHARE` | 0.5 | E6 |
| `THREAT_TURNS` | 2 | E7 |
| `MIN_GARRISON` | 1 (2 on a border or coast) | E7 |
| `RECALL_MARGIN` | 1 defender | E7 |
| `WAR_RATIO` | 1.5 | E13 |
| `WAR_MIN_SCORE` | 30 | E13 |
| `PACT_COST` | 0.5 | E13 |
| `RISK` | 0.5 | E11 |
| `ATT_DECAY` | 0.98 per turn (half-life about 34 turns) | E12 |
| `ATT_SCALE` | 50 | E13 |
| `OPP_WEIGHT` | 1.0 | E13 |
| `MILITARISTIC_TEMPER` | 0.3 | E13 |
| `WARS_WEIGHT` | 0.7 per war | E13 |
| `WEARINESS_WEIGHT` | 1.0 | E13 |
| `DECLARE_AT` | 1.0 | E13 |
| `LEARN` | 0.25 per review | E14 |
| `EXPANSION_NORM` | 2 cities per review | E14 |
| `SEA_NORM` | 6 ships | E14 |
| `THREAT_AGGRESSION` | 0.5 | E14 |
| `ATT_AGGRESSION` | 10 | E14 |
| `PEACE_AT` | 0.0 | E13 |
| `HORIZON_MIN` | 30 turns (wave 14: the gain counts over the turns left in the game, at least this; a fixed 60 from wave 8A, 30 before) | E10 |
| `SWITCH_MARGIN` | 0.10 | E10 |
| `GOV_COMMIT_TURNS` | 24 | E10 |
| `DEAL_MARGIN` | 10% | E11 |
| `GIVE_TECH_SHARE` | 25% | E11 |
| `GET_TECH_SHARE` | 1.5 | E11 |
| `PEACE_HOLD_TURNS` | 20 | E13 |
| `LOSING_WEIGHT` | 1.5 | E13 |
| `CITY_LOSS_SHARE` | 1.0 | E13 |
| `WAR_LENGTH_WEIGHT` | 0.5 | E13 |
| `WAR_LENGTH_TURNS` | 50 | E13 |
| `RECOVER_TURNS` | 10 | Evaluation |
| `MAX_UPKEEP_LOSSES` | 3 per game | Evaluation |
| `GROWTH_TURNS` | 60 | Evaluation |
| `GROWTH_TOLERANCE` | 10% | Evaluation |
| `IMAGINE_WIN_SHARE` | 0.6 | Evaluation |
| `FRONT_SITE_RADIUS` | 5 tiles (wave 6B) | E3 |
| `P_MENACE_SITE` | 10 per menacing city (wave 6B) | E3 |
| `HOSTILE_SITE_RADIUS` | 3 tiles (wave 6B) | E3 |
| `MAX_RETIRES_PER_TURN` | 2 (wave 6B) | E7 |
| `OUTCLASSED_TECH_FACTOR` | 2.5 (wave 6B) | E16 |
| `FRONT_WORKER_KEEPS` | 2 citizens (wave 6B) | E7 |
| `WORKER_DANGER_STEPS` | 2 tiles beyond the enemy's moves (wave 7B) | E7 |
| `ARRANGE_STARVING_FOOD` | 6 (shields 2, trade 1; wave 7B) | E15 |
| `MAX_HOME_GUARDS` | 64 cities (wave 7B) | Memory |
| `CAP_DETECT_CHANCE`, `CAP_DETECT_STEALTH_CHANCE` | 0.5, 0.05 (game values, AGENTS.md) | E18 (wave 8B) |
| `SAM_FIRE_CHANCE`, `SAM_FIRE_STEALTH_CHANCE`, `SAM_POWER` | 0.5, 0.05, 8 (game values, AGENTS.md, conquests.biq) | E18 (wave 8B) |
| `AA_DEFENCE_FACTOR`, `AA_SHOOTERS` | 10, 4 (game values, AGENTS.md) | E18 (wave 8B) |
| `CAMPAIGN_STRIKE_WEIGHT` | 1.5 | E18 (wave 8B) |
| `STRIKE_IMMINENT_STEPS` | 2 tiles | E18 (wave 8B) |
| `SOFTEN_STRIKE_WEIGHT` | 0.5 | E18 (wave 8B) |
| `THREAT_STRIKE_WEIGHT`, `OPPORTUNITY_STRIKE_WEIGHT` | 1.0, 0.3 | E18 (wave 8B) |
| `WALLS_STRIKE_VALUE` | 30 shields | E18 (wave 8B) |
| `AIR_RAID_TURNS` | 8 | E18 (wave 8B) |
| `CAP_PER_PLACE` | 1 fighter | E18 (wave 8B) |
| `RECON_TARGET_VALUE`, `RECON_FRONT_VALUE` | 20, 4 | E18 (wave 8B) |
| `SAM_MEMORY_TURNS`, `MAX_SAM_SUSPECTS` | 120 turns, 16 cities | E18, Memory (wave 8B) |
| `CITIES_PER_AIRCRAFT`, `MAX_STRIKE_AIRCRAFT` | 3, 6 | E9 (wave 8B) |
| `AIR_BUILD_TURNS` | 15 | E9 (wave 8B) |
| `MAX_CAP_FIGHTERS` | 4 | E9 (wave 8B) |
| `SEA_SHORTCUT_ETA` | 12 turns | E20 (wave 10) |
| `PORT_TRIES` | 3 ports | E20 (wave 10) |
| `VOYAGE_MAX_RISK` | 0.25 | E20 (wave 10) |
| `FLEET_ABORT_RISK` | 0.5 | E6, E20 (wave 10) |
| `AMPHIBIOUS_HOLD_SHARE` | 1.0 | E6, E20 (wave 10) |
| `SHIP_DANGER_REACH` | 1 tile | E20 (wave 10) |
| `LANDING_ENEMY_WEIGHT` | 2 turns per enemy | E20 (wave 10) |
| `MAX_FLEET_ESCORTS` | 2 | E20 (wave 10) |
| `MAX_FLEET_CARGO` | 8 units | E20 (wave 10) |
| `NAVAL_MAX_BUILD` | 2 transports | E9, E20 (wave 10) |
| `GATHER_WAIT` | 3 turns | E20 (wave 10) |
| `RETURN_MAX_TURNS` | 30 turns | E20 (wave 10) |
| `MAX_VOYAGES`, `MAX_VOYAGE_SHIPS` | 6, 12 | Memory (wave 10) |
| `GOLD_HURRY_SHARE` | 0.25 of the shields (wave 8A) | E10 |
| `WAR_ANARCHY_FACTOR` | 2 (wave 8A; at war only since wave 14) | E10 |
| `GOV_MIN_GAIN` | 3% of `V_now` (wave 8A) | E10 |
| `ANARCHY_BILL_MARGIN` | 20 gold (wave 8A) | E10 |
| `GOVERNMENT_TECH_FACTOR` | 6 (wave 8A) | E16 |
| `GOVERNMENT_GOAL_DEPTH` | 5 advances (wave 8A) | E16 |
| `PRESSURE_RADIUS` | 3 tiles (wave 8A) | E13 |
| `PRESSURE_CAP` | 2 (wave 8A) | E13 |
| `PRESSURE_SHARE` | 0.5 (wave 8A) | E13 |
| `TRIBUTE_TREASURY_SHARE` | 0.5 (wave 8A) | E13 |
| `MIN_TRIBUTE` | 10 gold (wave 8A) | E13 |
| `SCIENCE_FLOOR` | 40% (wave 8C) | E15 |
| `DEFICIT_COVER_TURNS` | 20 turns (wave 8C) | E15 |
| `BUILD_TAX_CAP` | 60% (wave 8C; 70% or the current tax before) | E9 |
| `OPENING_CITIES` | 3 (wave 11) | E8 |
| `SETTLER_SWITCH_LOSS` | 10 shields (wave 11) | E9 |
| `LONE_MEMBER_ABORTS` | on (wave 11) | E6 |
| `GROW_FOOD_FLOOR` | 2 food (wave 13) | E15 |
| `GROWING_CITY_TURNS` | 60 turns (wave 13) | E9 |
| `CITIZEN_REST_TURNS` | 20 turns (wave 13) | E9 |
| `MAX_CITY_NOTES` | 128 (wave 13) | Memory |
| `TAXMAN_GOLD` | 2 gold (wave 14; the rules' taxman output) | E10, E15 |
| `TAXMAN_FOOD` | 2 food (wave 14) | E10 |
| `ANARCHY_TAXMAN_SHARE` | 0.5 (wave 14) | E10 |
| `ANARCHY_SPARE_TURNS` | 1 turn (wave 14) | E10, E15 |
| `REVOLT_STRIKE_WANTED` | 2 attackers (wave 14) | E10 |
| `DESPOTISM_EXIT_TECH_VALUE` | 30 (wave 14) | E16 |

## Owner decisions

- (2026-12-13) Combat powers and bombard odds come from the game's code through the view,
  not re-derived by the agent.
- (2026-12-13) The first version's campaigns are by land only; amphibious invasions are
  step 8.
- (2026-12-13) The agent is named `sonata` (`AgentId(2)`), after the musical form; later
  agents may follow the theme.
- (2026-12-13) City-site weights change with the era (4 : 2 : 1, then 2 : 2 : 1) and use
  yields under the current government (E3).
- (2026-12-13) The "played well" checks in [Evaluation](#evaluation) stand as written,
  except that city growth is measured against the classic seats in the same game.
- (2026-12-13) Three departures made while building diplomacy are approved: the losing and
  war-length terms in E13, an advance given priced at 25% of its research cost (E11), and
  anger alone being able to start a war (E13).
- (2026-12-13) Four wave-4 changes are approved: an advance received is valued at 1.5× its
  research cost and one given to a rival we lead at its full cost (E11); a city lost while
  at war does not switch Sonata to Recover (E8; disorder and debt still do); and a peace
  holds `PEACE_HOLD_TURNS` (20) before Sonata may declare war again (E13).
- (2026-12-13) Wave 6A, campaigns that launch and take cities (the owner asked the lead to
  do what it thinks best; these are its choices): a siege unit is compared with an
  attacker by shield cost, not unit count, and credited for surviving to serve again
  (E18); research leans towards Mathematics and the next siege unit while a campaign
  target exists, bounded like the attack lean (E16); a rival city's Walls are shown in
  the view when the seat can see the city, remembered from last sight otherwise, and E5's
  estimate uses them; E5's expected-kills walk carries the damage a losing attacker does,
  and a siege assaults as a whole when the walk gives a good chance of taking the city
  (E2, E5).
- (2026-12-13) The `sonata-siege` scenario's target has City Walls and 6 Archers, so the
  control without siege units still fails under the new E5 walk. From this date the owner
  gave the lead autonomy to make design decisions and finish the remaining steps; each such
  decision is recorded here as the lead's choice.
- (2026-12-13) Wave 7B (the lead's choices under the owner's autonomy): campaigns leave
  home the defenders a city a seen enemy can reach, or a city on the front of a war, still
  lacks (E7's home guard, kept in memory each turn); a besieged city takes back units of a
  campaign still mustering; a city short of defenders under a war threat builds a defender
  before City Walls; under Despotism and the other governments that hurry with citizens, a
  city an enemy can attack next turn hurries its defender down to size 1; Workers walk to
  a city when a seen enemy at war could capture them (E7); and the citizen arrangement weighs
  food `ARRANGE_STARVING_FOOD` in a starving city and never starves a city at its size limit
  (E15). Over the 12 seeds the cities lost fell from 22 to 11, the Workers lost from 111 to
  7, the final cities rose from 134 to 143, and seed 7's growth check passes. Sonata still stays in Despotism in most games (E10 finds Republic's unit
  gold eats its gain, Monarchy is researched late), which keeps gold from buying defenders.
- (2026-12-13) Wave 8A (the lead's choices under the owner's autonomy): E10 values a
  government by what it gives, measured by the view (its food, shields and trade under
  any government, the units' gold beyond its free support, and the anarchy's length),
  plus a quarter of its shields where gold may hurry production, less war weariness
  always; the anarchy is charged what it loses against now, over a 60-turn horizon, and
  twice on a war footing; Despotism is never a target; the revolution waits only for the
  anarchy's unit gold (buildings cost nothing in anarchy), and saving for it does not
  starve E7 or E9 (E10). Research values a government at six times its gain in that
  measure, up to five advances away (E16). After a lost war Sonata stays on a war footing
  while it remembers the loss (E8). Every city lost at war is put down to a rival, the
  razed and out-of-sight ones included; enemy soldiers at our cities stronger than our
  defenders push E13 towards peace; a refused peace is asked again at each review, with
  tribute of up to half the treasury (E13). Over the 12 seeds (wave 7 totals first):
  revolutions 2 to 5 (Monarchy in seeds 7, 99, 5, 11 and 31, each after a 2-turn
  anarchy), peace proposals 47 to 65, peaces made 10 to 16, rival cities taken 9 to 11,
  final cities 144 to 155, cities lost 14 to 24; score above the best classic seat in 4
  games (5 before), and Sonata's score total 4,272 to 4,381. Seed 17 now asks for peace
  8 turns after Rome declares and makes it, losing 3 cities (5 before). All scenario checks pass; seed 7's growth check
  fails (Sonata 2.5 against 2.7 needed, the classic seats' average rising from 2.54 to
  3.04 as they fought Sonata less), the only harness check that fails.
- (2026-12-13) Wave 7A (the lead's choices under the owner's autonomy): only units stronger
  in attack than defence count toward a campaign's expected kills and are ranked at launch
  (E5); a running campaign judges its attackers with `COMMITTED_FLOOR_ODDS` (0.06) instead
  of the launch floor, and holds and is reinforced while `K` is at least
  `CAMPAIGN_HOLD_SHARE` of the seen defenders (E6); the losses check counts units lost,
  not hit points (E6); the force gathers in the staging city and marches as one stack
  (E5); siege guns rally on a tile beside the target they can reach, and the bombardment
  plan counts `SIEGE_WALL_ROUNDS` rounds against Walls (E18); campaign demand builds for
  the best target that fits the build caps, in up to `DEMAND_STAGES` batches (E5); unseen
  cities are assumed to hold up to `MIN_ASSUMED_DEFENDERS` from what the rival's other
  cities showed (E5); and the attack and siege research leans apply under any government,
  at `LEAN_GOVERNMENT_SHARE` while a better government is still to research (E16).
- (2026-12-13) Wave 8B (the lead's choices under the owner's autonomy): fixed-wing aircraft
  fly their own missions each turn from `air.rs` (E18), in the order CAP, recon, strikes,
  rebase; a strike flies only when its expected value, after the chance of being stopped by
  seen fighters, a suspected SAM Battery or up to 4 seen anti-air units, beats the expected
  loss of the aircraft. A SAM Battery is not visible on the map, so an aircraft lost over a
  city with no seen anti-air or fighter cover marks that city as a SAM suspect in memory
  (version 7) for `SAM_MEMORY_TURNS`. Cities outside a campaign are struck for their Walls
  only, because bombers that empty a city before an assault is ready leave a seen-empty
  city the campaign does not trust (E5). A siege walks into a city its strikes or guns
  emptied even on a waiting turn (a one-line change in `campaigns::siege`). Bombers are
  built only while a war gives them a use, one at a time and at most one per
  `CITIES_PER_AIRCRAFT` cities; counter-air (a SAM Battery for a bombed city, else an
  anti-air unit, else fighters up to `MAX_CAP_FIGHTERS`) only for a city an observed air
  threat can reach, and a bombed city switches to it at once. The hooks are in
  `plans::production_for` (two calls) and `choose_production` (the bombed-city switch).
  The new `sonata-air-strike`, `sonata-air-cover` and `sonata-air-recon` scenarios pass at
  seeds 42, 7 and 99. Aircraft do not appear in the 200-turn games, whose 12-seed totals
  stay level (campaigns launched 36 to 37, captured 7 to 8, cities lost 14, final cities
  144 to 143).
- (2026-12-13) Wave 10 (the lead's choices under the owner's autonomy): amphibious campaigns
  (E20, `naval.rs`). A rival city off our land, or one our land reaches only in
  `SEA_SHORTCUT_ETA` turns or more, is appraised by sea from our nearest ports with E5's
  value and odds, its score lowered by the voyage's risk from seen enemy warships. Routes
  keep to water the fleet may end its turns on without the chance of being lost at sea, so
  no voyage gambles on a sinking roll; the landing is a land tile beside the target chosen
  by enemies beside it, turns at sea and defence. Transports, and one escort once enemy
  navies have been seen, are asked for only for a live amphibious target, within the
  affordability of campaign attackers (a hook in `plans::production_for` after the
  attacker hook). The force musters and boards in the port, and the fleet sails as one
  stack, escorts included. It waits in port while the route's risk passes
  `VOYAGE_MAX_RISK`, and turns back at sea when the danger where it stands passes
  `FLEET_ABORT_RISK`. It also turns back, before landing, when the target in sight shows
  more defenders than the force can take (`AMPHIBIOUS_HOLD_SHARE`, stricter than a land
  campaign's hold, since no reinforcement can cross). Once landed, the land March and Siege
  take over. When the campaign ends, the fleet brings home the units that cannot walk to
  one of our cities. Ships and homeward units are held by the voyage in memory (version 8)
  with no plan, so no plan expiry or other layer touches them; E7 never recalls a unit
  aboard. E7 does not yet answer seen enemy transports off our coast. The new
  `sonata-sea-invasion`, `sonata-sea-escort` and `sonata-sea-abort` scenarios pass at seeds
  42, 7 and 99. In the 200-turn games Sonata asked for transports in four seeds and built
  Galleys in three, but launched no amphibious campaign (the targets its Galleys could
  reach needed more soldiers than two Galleys carry, or the war ended). The 12-seed totals
  stay level: campaigns launched 37 to 36, captured 8 to 9, cities lost 14, final cities
  143 to 145.
- (2026-12-13) Wave 8C (the lead's choices under the owner's autonomy): the extra cities
  lost after wave 8 came mostly from science starvation, not from the government choice
  itself. Under Monarchy (2 free units per town against Despotism's 4), E15's reserve of
  upkeep turns set science to 0-10% for 50-90 turns in seeds 5, 7 and 31 while 300-450 gold
  sat idle, so Spearmen met Legionaries and Medieval Infantry. E15 now keeps science at
  `SCIENCE_FLOOR` (40%) or more whenever the treasury could carry the deficit for
  `DEFICIT_COVER_TURNS` (20) above the rush reserve. `BUILD_TAX_CAP` drops from an earlier wave's 70
  to `100 - SCIENCE_FLOOR` (60), and E9 no longer raises the cap to the current tax, which
  had let unit counts ratchet up (seed 7: 9 to 45 units, about 21 gold of upkeep against
  29-36 of trade). E7: Workers in sight of an enemy walk only as far as they reach this
  turn, and a fleeing Worker heads for the city it reaches soonest by its route (wave 8
  lost 61 Workers, 55 of them in seeds 5 and 7; seed 7's growth failure came from
  rebuilding them for a citizen each). E3: at war, a Settler rechecks its site and
  replans if the site is no longer good, and with no site it shelters in a city instead
  of exploring; a rival at war counts as menace 2 for the front-site exclusion (about 8
  wave 8 cities were founded in a war on sites chosen in peace and lost at size 1). E13:
  `other_wars` also counts a rival that took one of our cities and is still remembered,
  or one that has warned us, so Sonata no longer declares a new war the turn after peace
  with an attacker (seed 31). Rates set by E15 leave a `rates` trace. Leads 1 and 4 of
  the brief (research toward a government, the war footing after a lost war) were left as
  wave 8A built them; the pop-rush to size 1 under siege was also kept, since those cities
  fell either way. Expanding during a war (Settlers built at war on safe sites) was tried
  and dropped: losses fell to 7-11 but cities taken fell to 4-8. Over the 12 seeds
  (wave 7, wave 8, wave 8C): cities lost 14, 24, 5; rival cities taken 9, 14, 10; campaigns
  launched 36, 30, 28 and captured 7, 13, 8; final cities 144, 161, 169; every harness
  check passes, seed 7's growth check included (2.83 against classic 2.91, 97%), and all 31
  `sonata-*` scenarios pass at seeds 42, 7 and 99. No memory change.
- (2026-12-13) Wave 9 (the lead's choices under the owner's autonomy): E3's site tie-break
  is built (`sites::tie_break`: E3's choice and the best other site within
  `SITE_TIE_PERCENT`, at least `SITE_TIE_MIN_APART` away, each played in its own imagined
  game until the settler founds, the new city's food and shield surplus averaged over the
  turns it stands) and switched off (`SITE_TIE_BREAK`). Sieges get the budget first: each
  turn starts by keeping back their share for every campaign marching or at its siege, and
  a tie-break plays `SITE_IMAGINE_TURNS` a site only when that many are left, else down to
  `SITE_IMAGINE_MIN_TURNS` (the cheaper form), else not at all; both sites must be founded
  inside the window. Outside a tie-break E3's choice is unchanged (an early version that
  scored more candidates changed it through roads, which make the exact travel shorter
  than the guess, and broke `sonata-buildup-siege`). The on/off comparison, over the 12
  harness seeds and 12 more (2, 4, 6, 8, 9, 10, 12, 14, 15, 16, 18, 19): the tie-break
  fired 1 to 6 times a game but changed 8 of the 24 games, 4 for the better (seeds 17, 10,
  12, 18) and 4 for the worse (3, 4, 14, 16); Sonata's score fell 83 in total (4,387 to
  4,366 on the harness seeds) and seed 3's growth check failed (2.2 against classic 2.65).
  Its signal, the surplus of a city of one for a turn or two, is too weak to beat E3's
  score, so it is off; the code, the budget ledger and the new `sonata-site-imagine`
  scenario stay (the scenario checks the tie-break's choice when it runs and E3's choice
  when it does not, and passes at seeds 42, 7 and 99 either way). Siege imagining
  (`SIEGE_IMAGINING`) stays on: in the full games it changed 6 of the 24, 3 better (42,
  99, 2) and 3 worse (23, 4, 19), score +5 in total and no check changed, short of
  `IMAGINE_WIN_SHARE`; but `sonata-strike-force` fails without it (three Archers assault at
  once and die, where waiting a turn takes the town on turn 47). Five samples a siege
  instead of three changed 8 games and helped one, so `SIEGE_SAMPLES` stays 3. With
  imagining off (`--no-imagine`) every harness check passes on all 12 seeds and no fault
  appears. 12-seed totals, imagining on (wave 8C, wave 9) and off: campaigns launched 28,
  28, 27; captured 8, 8, 9; rival cities taken 10, 10, 11; cities lost 5, 5, 6; final cities
  169, 169, 165; Sonata's score 4,387, 4,387, 4,366. No memory change (the ledger is not
  saved).
- (2026-12-13) Wave 11 (the lead's choices under the owner's autonomy): the last three
  full-game checks are measured (Evaluation, "How the last three are measured"). Sonata
  reports its own evidence from its view and memory (`sonata/audit.rs`: `expansion` at each
  review, `city_threat` for each own city a seen enemy can reach within `THREAT_TURNS`,
  `survivors` on every campaign end, `campaign_losses` and `campaign_released`), and the
  `seats` analyzer judges it against the game's own founding and ownership events. The
  readings chosen where the wording was loose: a stall needs a city able to build a Settler
  at two Expand reviews in a row (one review period, so a city that only just grew is not
  counted); a campaign lost all in one turn is counted but does not fail, one lost over two
  or more turns does; "saw coming" is a report at most `THREAT_TURNS` turns before the loss.
  The seats analyzer also counts `agent.trace_limit` (the harness fails `traces_complete`),
  the harness lists checks it cannot judge apart from those that ran, and `--imagine-pair`
  sums on-better, off-better, ties and missing games against `IMAGINE_WIN_SHARE` (a
  missing game counts against imagining). With the measures in place, on the wave-9 code,
  `keeps_founding_cities` failed in six seeds (the first review saw no site in the little
  land explored and chose Build, and the capital spent up to 20 turns on a Granary), and
  seed 13 lost a three-Archer campaign in one turn. Fixed in play: E8 stays Expand in the
  opening (`OPENING_CITIES`), and E9 switches one city to a Settler when the switch costs
  at most `SETTLER_SWITCH_LOSS` shields (`plans::settler_switch`); a lone surviving campaign
  member away from its siege aborts (`LONE_MEMBER_ABORTS`), after seed 42 lost a two-Archer
  campaign one unit a turn. Tried and dropped: holding a Settler until its city would have
  grown back four turns sooner (with aborting at half losses, captures 8 to 2, cities lost
  5 to 15; alone in the opening, captures 9 to 4, cities lost 5 to 12, and stalls came
  back), and aborting at half losses for every force. 12-seed totals, wave 9 and wave 11:
  campaigns launched 28 to 30; captured 8 to 9; rival cities taken 10 to 9; cities lost 5
  to 5; final cities 169 to 185; Sonata's score 4,387 to 4,541; every check passes on all
  12 seeds (`cities_lost_undefended` 0 in each: all five losses were seen coming and
  defended). No memory version change (the release and loss notes are not saved). Steps 1
  to 9 of the order of work are complete; `docs/WRITING_AN_AGENT.md` collects the lessons
  for the next AI.
- (2026-12-13) Wave 12 (the lead's choices under the owner's autonomy): the review's
  correctness findings 1 to 6 (`docs/SONATA_REVIEW_AND_TUNING.md`) are fixed. (1) E12/E13
  start or stop each war's clock before counting the cities lost since our last turn
  (`rivals::record_wars`), so a city taken with the declaration stays in `lost_in_war`.
  (2) A settler whose site is abandoned (war on its way, or unreachable) has its engine
  go-to cancelled before it re-chooses a site or shelters (`tactics::stop`), so the
  engine no longer walks it on to the old site after the turn
  (`sonata-settler-war`). (3) New recurring upkeep keeps the science floor wherever it
  can: production and spare gold share `economy::upkeep_room`, the net at the floor tax
  (`build_tax`: the highest legal tax, in the government's 10-point steps and within its
  maximum rate, that leaves science at `SCIENCE_FLOOR` after the current luxury; where no
  split keeps the floor, the least legal tax) beyond the reserve's need, or past that only
  as far as E15 would still hold the floor with the treasury carrying the deficit
  (`floor_carried`), never above the net at the highest legal tax up to `BUILD_TAX_CAP`
  (the room before). E15's low-treasury exception is unchanged and is the only time the
  tax goes above the floor. Counting on the floor tax alone cost too much: with 20%
  luxury it held back the strike force and garrison budget for whole wars (seed 7 lost
  six cities against none), and on the 12 harness seeds of wave 9 lost 12 cities against
  3 with the old room; the carried treasury restores seed 7 and keeps science at the
  floor while it lasts. (4) Imagined games keep what the seat can observe: a rival city's
  buildings as the map shows them (walls and the other map-visible buildings, live where
  the seat sees the tile, else as last seen; nothing else), and each seen unit's veteran
  rank and fortification, so E5's forecasts agree with the real game's before any move.
  (5) The agent brain forgets only the news its turn opened with: news its own turn
  produced (a proposal refused, a deal made) is read once, at the start of its next turn,
  saved games included. (6) The siege comparison credits only rival losses it confirms
  (a unit seen near the target before and nowhere now, on a tile we still see) and, on
  the wait branch, marches the campaign's other units after the imagined turn and
  assaults with every unit then in place. No new constants and no memory version change.
  12 harness seeds, wave 11 and wave 12 (merged): campaigns launched 30 to 30; captured 9
  to 8; rival cities taken 9 to 10; cities lost 5 to 12; final cities 185 to 172. Most
  games diverge late (seeds 42, 99, 17 and 23 are unchanged) and the losses are mostly
  new size-1 cities razed in wars declared on us, so 12 fresh seeds (2, 4, 6, 8, 9, 10,
  12, 14, 15, 16, 18, 19) were also played with both builds: launched 30 to 32, captured
  11 to 8, taken 14 to 11, lost 18 to 14, final cities 119 to 125. Seed 3's growth check
  fails (agent 2.5 against classic 3.25; wave 11 passed it at 2.83 against 3.04): with
  walls and confirmed losses in the forecast the seat does not declare war at turn 182, so
  it stays Expand and its city founded at turn 138 pays a Worker, a Settler and a Worker
  (three citizens) in the last 17 turns before it is measured. The same check fails at
  wave 11 on three fresh seeds (10, 16 and 18) alike. Not tuned here; it is left for the
  lead.
- (2026-12-13) Wave 13 (the lead's choices under the owner's autonomy): young cities
  grow. Over the 24 wave-12 games (12 harness and 12 fresh seeds) Sonata's counted cities
  were already larger on average than the classic seats' (3.42 against 2.93) and paid
  fewer citizens before age 60 (2.2 against 2.9), but the growth check fails per game on a
  few cities, and two causes stood out. Small cities made little food: 1.0 to 1.2 a turn
  at size 4 or less against 1.5 to 2.0 for the classic seats, a fifth of them none, as
  E15's arrangement kept a forest or mined hill over grassland; E15 now has a food floor
  (`GROW_FOOD_FLOOR`, `sonata-food-floor`). And young cities paid citizens again and again
  (seed 3's city of turn 138 four in 57 turns, seed 11's of turn 136 two Settlers and a
  Worker); E9 now lets a growing city (held fewer than `GROWING_CITY_TURNS`) pay at most
  once every `CITIZEN_REST_TURNS` and build a Worker only keeping `FRONT_WORKER_KEEPS`,
  kept in a new city block in memory (version 9; version 8 still reads, its cities
  counting as old; at most `MAX_CITY_NOTES`). Tried and dropped, each over the 24 games: a
  hard block on growing cities (final cities 297 to 231); letting a resting city pay when
  it kept three citizens (two other checks failed); weighting food in E10's government
  value to leave Despotism sooner (few more switches, more cities lost); a settler escort
  to sites on a menacing rival's front, a site penalty for a city centre under 2 food,
  no Great Wonder in a city able to found while expanding, and a larger `settler_switch`
  allowance for productive cities (together: cities lost 26 to 32, growth and founding
  failures at seeds 31, 9, 16 and 19). Results, wave 12 and wave 13: 12 harness seeds,
  campaigns launched 30 to 24, captured 8 to 4, rival cities taken 10 to 4, cities lost 12
  to 11, final cities 172 to 153, and every check passes on all 12 (growth at seed 3 now
  92%; seeds 7 and 13 pass narrowly at 95% and 92%); 12 fresh seeds, launched 32 to 31,
  captured 8 to 5, taken 11 to 8, lost 14 to 15, final cities 125 to 126, growth failing
  at seed 10 only (four seeds before: 10, 14, 16 and 18) and founding at 9 and 16 (9, 16
  and 19 before). Pooled over the 24 games Sonata's counted cities average 3.75 against
  the classic 2.89. The young size-1 cities lost in wars declared on us are not fewer
  (26 to 26); Sonata stays in Despotism, where it cannot buy a defender, in about half the
  games, and that remains open.
- (2026-12-14) Wave 14 (the lead's choices under the owner's autonomy): Sonata leaves
  Despotism. In the 24 wave-13 games (12 harness and 12 fresh seeds) it adopted Monarchy in
  10 and stayed in Despotism, where it cannot buy a defender, in the rest. Measured at every
  review: the view's gain for Monarchy was thin (0 to 10% of E10's `V`, as Sonata's two to
  three units per city are free under Despotism and paid under Monarchy) and did not repay
  a six- or seven-turn anarchy over 60 turns; the anarchy's bill (every unit a gold a turn,
  no tax) was 95 to 650 gold against treasuries of 25 to 300, and the fund saving for it was
  recomputed each turn and came and went; two games never researched Monarchy; and E8's
  war footing doubled the anarchy's cost after a lost war. So E10 counts the gain over the
  turns left in the game (`SeatView::turn_limit`, a new view query, less the turn, at least
  `HORIZON_MIN`), leaving Despotism asks no `GOV_MIN_GAIN`, the war factor applies only at
  war, and no revolution starts at a critical moment (an enemy at war able to reach a city
  short of its defenders, or a strike force at most `REVOLT_STRIKE_WANTED` short). The
  anarchy is paid partly by taxmen (anarchy wastes all shields and trade but not a
  taxman's gold), which E15 sets through the anarchy and releases after it, and the bill
  counts `ANARCHY_TAXMAN_SHARE` of the taxmen the cities' food could carry plus
  `ANARCHY_SPARE_TURNS`. The fund follows the review's wanted government; while one is
  wanted E9 builds no peacetime strike attackers; and in Despotism E16 values an advance
  allowing a better government at least `DESPOTISM_EXIT_TECH_VALUE`. New scenarios:
  `sonata-anarchy-taxmen` and `sonata-thin-gain` (the latter fails with the wave-13 test).
  Tried and dropped: paying the anarchy with Coinage (anarchy wastes every shield, so it
  made nothing); a taxman share of 0.75 with no spare turn (a seven-turn anarchy emptied the
  treasury and the guard disbanded 11 of 23 units); a running campaign as a critical moment
  (it blocked most reviews in seeds 42, 4 and 15); and a fixed 100-turn horizon with
  `GOV_MIN_GAIN` kept (12 of 24 games adopted Monarchy). Pop-rushing defenders under
  Despotism was not tried. Results, wave 13 to wave 14: Monarchy adopted in 16 of 24 games
  (10 before; harness seeds 7, 1, 5, 11, 17, 23 and fresh 2, 8, 9, 10, 12, 14, 15, 16).
  12 harness seeds: launched 24 to 24, captured 4 to 6, rival cities taken 4 to 6, cities
  lost 11 to 9, final cities 153 to 165, score 4349 to 4392, every check passes on all 12.
  12 fresh seeds: launched 31 to 27, captured 5 to 7, taken 8 to 7, lost 15 to 14, final
  cities 126 to 161, score 3759 to 3935; failing checks growth and campaigns_end_orderly
  at seed 10 (a campaign destroyed piecemeal at turn 131, before its anarchy), founding at
  9 and 16 (growth at 10 and founding at 9 and 16 before). Cities lost at size 1 or 2: 14
  of 23 over the 24 games, against 17 of 27 in wave 13's last 24-game run. Still open: in
  8 games the bill is never in hand, as Sonata's army (up to 4.6 units a city at seed 42)
  costs more each turn of anarchy than the treasury saves.
