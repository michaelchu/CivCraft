# Strategist: a new computer player

Status: **draft for owner review** (2026-12-12). Written that day against
`claude/sleepy-babbage-gk2iwd` after the AI interface work
([`2026-12-12-ai-interface-design.md`](2026-12-12-ai-interface-design.md), "the interface
spec"). The name `strategist` and id 2 are proposals.

Every equation and constant below is a **proposal to review with the owner**. None comes
from a Civ III or Freeciv source unless it says so; the AI's policy is custom, as the
interface spec allows. Constants are collected in [Constants](#constants) so they can be
tuned in one place.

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
| **Plans** | Every turn; plans span many turns | Settling, worker jobs, defense, campaigns | Each plan: id, kind, goal, units, phase, expiry |
| **Tactics** | Every turn, unit by unit | Concrete `Command`s through `SeatTurn::apply` | Nothing |

Early review triggers: a war declared on us or by us, a city lost or taken, a new
government available, a campaign ended.

Code lives in `crates/civcraft-agents/src/strategist/`, one module per layer plus `memory`
and `odds`. Off-turn `Prompt`s are answered by the same layers (production by the plan
layer, research and government by the strategy layer, deals by a diplomacy module).

## Memory

A versioned, compact binary encoding (a version byte first; an unknown version is read as
empty, so the agent starts fresh rather than misreading). Contents:

- posture, its start turn and next review turn;
- plans (up to `MAX_PLANS`), each with an expiry turn;
- unit assignments (unit id → plan id);
- a short history of rivals seen (last seen strength, last war) for threat estimates.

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

`size_goal` = 6 (the size limit without an Aqueduct). A site must be at least
`MIN_CITY_SPACING` tiles from our other cities and allowed by `can_found_at`. When two
sites score within `SITE_TIE_PERCENT` of each other, an imagined game settles both for
`SITE_IMAGINE_TURNS` and keeps the one with more food and shields (as the scripted agent
does now).

### E4. City value (for campaign targets)

```
V_city = K_SIZE · size + K_WONDER · wonders_known + K_RESOURCE · resources_in_cross
         + K_CAPITAL if it is a capital
```

Only what the seat has seen counts; a city last seen long ago keeps its last seen size.

### E5. Campaign target and launch

For each known rival city reachable by land (or by sea with transports we own):

```
score = V_city / (1 + ETA / ETA_SCALE) · hold_factor
```

- `ETA` = travel turns of the slowest unit in the force to the staging tile, then the city.
- `hold_factor` = 1 if the city is within `HOLD_DISTANCE` of one of ours, else
  `FAR_HOLD_FACTOR` (a far city is hard to keep).

Expected kills of the force against the city's defenders, attacking in order of best odds
first, each attack against the best defender left:

```
K = Σ_attackers P_win(attacker vs best remaining defender)
launch if  K ≥ UNSEEN_MARGIN · defenders_seen  and  force has at least one unit that can take the city
```

`UNSEEN_MARGIN` covers defenders we cannot see. A campaign is started against a rival
we are at war with, including one E13 has just decided to declare war on.

### E6. Campaign abort and expiry

```
expiry = launch_turn + 2 · ETA + EXPIRY_SLACK
abort if  losses_strength > ABORT_LOSS_SHARE · committed_strength
       or K (recomputed) < defenders_seen
       or turn ≥ expiry
```

where strength = Σ attack × hp / max hp. On abort, units fall back to the nearest own city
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

### E8. Posture

Posture is one of **Expand**, **Build**, **War**, **Recover**. At each review:

```
M_r = our_military_strength / rival_r_strength_seen       (strength as in E6)
```

- **Recover** if treasury is negative, a city is in disorder for 2+ turns, or we lost a
  city since the last review.
- else **War** if we are at war with anyone (E13 decides which wars to start and end).
- else **Expand** while good sites remain (E3 score above `SITE_MIN_SCORE`).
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

### E10. Government switch

At a review only:

```
switch to g if  (V_g − V_now) · HORIZON  >  anarchy_turns · V_now · (1 + SWITCH_MARGIN)
```

`V` = estimated per-turn food + shields + trade of the empire under that government (from
the view's government data, see below). After a switch the next government review is at
least `GOV_COMMIT_TURNS` away.

### E11. Deals

The strategist both accepts and proposes deals, with any clause the game offers (gold,
technology, maps, contacts, Right of Passage, Mutual Protection, Military Alliance, Trade
Embargo, peace, vassalage). A deal's value to us:

```
value = Σ what we get − Σ what we give − RISK · (military value of what we give to a rival
        with attitude < 0)
```

- gold at face value; a technology at its research cost (E9's weights for what it unlocks);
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

Owner decision (2026-12-12): the strategist starts and ends wars and makes deals on its own,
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
desire_r = OPP_WEIGHT · opportunity_r  −  att_r / ATT_SCALE  +  temperament
           −  WARS_WEIGHT · wars_already_fought  −  WEARINESS_WEIGHT · weariness
           −  pact_cost_r

opportunity_r = (best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)
```

- `temperament` is `MILITARISTIC_TEMPER` for a civilization with the verified
  `militaristic` trait, else 0 (no trait is inferred from a name).
- `pact_cost_r` is `PACT_COST` if declaring would break a pact or deal with r (Civ III
  reputation: every civilization in contact remembers), else 0.
- `weariness` is the share of our cities with war-weariness unhappiness.

**Declare war** on r when `desire_r > DECLARE_AT` and we are at peace with r.
**Seek peace** with r (propose it, and accept it if offered) when `desire_r < PEACE_AT`
while at war. `DECLARE_AT > PEACE_AT`, so a war is not started and ended over a small
change. A war r started lowers `att_r` sharply, so the strategist fights back rather than
making peace at once, unless losing badly drives `M_r` and `opportunity_r` down.

Mutual Protection and alliance obligations are the game's: a forced declaration happens
whatever desire says.

### E14. Reading rivals by their traits

Owner decision (2026-12-12): the strategist uses each rival's civilization traits to
predict how it may act. A person knows a civilization's traits once they meet it (the
Civilopedia lists them), so this is fair. Only the verified traits in the civilization
data count; none is inferred from a name.

For each rival r met, the strategist keeps four expectations from 0 to 1, saved in memory:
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
- **E13 war**: a rival's expected aggression lowers `att_r` by
  `ATT_AGGRESSION · aggression_r` when it is our neighbor (we expect trouble), and a rival
  with high expansion that is racing us for land raises its `opportunity_r`.

## Faults designed out

| Classic fault | Design answer |
| --- | --- |
| War plans that never expire | Every campaign has an expiry (E6); posture and every war are re-decided at each review (E8, E13) |
| Government flip-flops | Switches only at reviews, must repay anarchy (E10), then commit `GOV_COMMIT_TURNS` |
| Armies with no job | Every military unit is assigned (garrison, escort, campaign, reserve); the turn ends with a check, and an unassigned unit is traced as a fault |

## View additions

Each is added to `SeatView` only when the step that needs it starts, with a test that it
gives nothing hidden from the seat.

- **Combat powers**: attack power of our unit against a tile, and defence power of a seen
  unit there against it. A person can work these out from known stats and terrain;
  modifiers the seat cannot see (unseen buildings) use what the seat knows.
- **Tile yields**: food, shields, trade of a seen tile, now and with each improvement.
- **Reach**: own and seen units' travel turns to a tile (`move_path` today gives a path,
  not turns).
- **City details**: food box and surplus, shield surplus, happiness, buildings.
- **Diplomacy**: pacts, wars and treaties the seat is party to; rivals it has met.
- **Rivals' civilizations**: the civilization and verified traits of each rival met
  (public knowledge in Civ III), and wars and peace between met rivals as the seat is told.
- **Government estimates**: the seat's empire yields under each available government.

## Evaluation

Owner decision (2026-12-12): the aim is that the game is played well, not that the classic
AI is beaten. "Played well" is judged by checks on the strategist's own play, in two kinds
of run.

### Focused scenarios

Registered headless scenarios (`crates/civcraft-scenarios`), each a staged situation with
pass/fail checks, run at seeds 42, 7 and 99. One per behavior, added with the step that
builds it:

| Scenario | Passes when |
| --- | --- |
| `strategist-settle` | Settlers found cities on the best sites by E3, none idle for more than 2 turns |
| `strategist-defend` | A city facing a visible attack force gets the defenders E7 asks for before the force arrives |
| `strategist-campaign` | A force that can take a weak city musters, marches and takes it |
| `strategist-withdraw` | A campaign whose target is reinforced beyond its odds aborts and the units go home |
| `strategist-expiry` | A campaign that cannot reach its target ends at its expiry turn |
| `strategist-government` | No government change within `GOV_COMMIT_TURNS` of the last, and none that does not repay its anarchy |
| `strategist-recover` | A seat in debt and disorder leaves Recover posture within `RECOVER_TURNS` with no repeated upkeep losses |

### Full games

12 seeds (42, 7, 99 and nine more fixed in the harness), the strategist in one seat and
classic AI in the others, 200 turns. In every game:

- **No structural faults.** No campaign past its expiry, no military unit unassigned at the
  end of a turn, no government flip-flop (the existing `government_flip_flop` and
  `government_revolution_repeats_current` analyzer findings stay empty).
- **Sound economy.** At most `MAX_UPKEEP_LOSSES` forced upkeep losses (sold buildings or
  disbanded units) in the game, no city in disorder more than 2 turns in a row, research
  never stalled for want of a choice.
- **It grows.** Every city it holds reaches size 6 within `GROWTH_TURNS` of founding unless
  its land cannot feed it, and it keeps founding cities while E3 finds sites.
- **It fights sensibly.** Every campaign ends in a capture or an orderly withdrawal, and no
  city is lost to a force it could see at least `THREAT_TURNS` ahead without first trying
  to defend it (E7).

Score, cities and technologies are reported beside the classic seats' for reference only;
no result against classic fails the run.

### Choosing an AI and replacing the classic one

Owner decision (2026-12-12): the owner picks which AI plays each seat when starting a game
or a headless run (`--seat-agent` today; the desktop choice is a later stage of the
interface spec). The classic AI stays until the owner judges the strategist's play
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
It is the first piece of work.

## Order of work

1. Harness (`scripts/check-strategist.sh` or a headless option) and the fault checks.
2. Skeleton: memory, layers, assignments; plays as well as `scripted`.
3. Economy: E3, E9, workers, research; the growth and economy checks pass in peaceful games.
4. Defense: E1, E7.
5. Campaigns: E2, E4–E6, E8.
6. Diplomacy and government: E10–E14.
7. Tune imagining against the on/off comparison.

## Constants

All proposals, to tune against the harness and only with the owner.

| Constant | Proposal | Used in |
| --- | --- | --- |
| `REVIEW_TURNS` | 8 | Strategy |
| `MAX_PLANS` | 32 | Memory |
| `VETERAN_BONUS` | 25% of cost per rank | E2 |
| `ATTACK_MIN_ODDS` | 0.60 | E2 |
| `SIEGE_MIN_ODDS` | 0.40 | E2 |
| `W_FOOD`, `W_SHIELD`, `W_TRADE` | 3, 2, 1 | E3 |
| `B_FRESH_WATER` | 6 | E3 |
| `B_COAST` | 4 | E3 |
| `B_RESOURCE` | 3 | E3 |
| `P_OVERLAP` | 2 per tile | E3 |
| `P_DISTANCE` | 0.5 per tile | E3 |
| `P_TRAVEL` | 1 per turn | E3 |
| `MIN_CITY_SPACING` | 3 tiles | E3 |
| `SITE_TIE_PERCENT` | 10% | E3 |
| `SITE_IMAGINE_TURNS` | 5 | E3 |
| `SITE_MIN_SCORE` | 40 | E8 |
| `K_SIZE`, `K_WONDER`, `K_RESOURCE`, `K_CAPITAL` | 10, 40, 10, 50 | E4 |
| `ETA_SCALE` | 10 turns | E5 |
| `HOLD_DISTANCE`, `FAR_HOLD_FACTOR` | 8 tiles, 0.5 | E5 |
| `UNSEEN_MARGIN` | 1.3 | E5 |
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
| `HORIZON` | 30 turns | E10 |
| `SWITCH_MARGIN` | 0.10 | E10 |
| `GOV_COMMIT_TURNS` | 24 | E10 |
| `DEAL_MARGIN` | 10% | E11 |
| `RECOVER_TURNS` | 10 | Evaluation |
| `MAX_UPKEEP_LOSSES` | 3 per game | Evaluation |
| `GROWTH_TURNS` | 60 | Evaluation |
| `IMAGINE_WIN_SHARE` | 0.6 | Evaluation |

## Open questions for the owner

- Name and id (`strategist`, 2).
- The "played well" checks in [Evaluation](#evaluation): anything missing, or too strict?
- Should campaigns come before the economy checks pass, given they are the headline
  feature?
- Combat powers in the view: acceptable as "what a person could work out", or should the
  agent derive them from unit stats and terrain itself?
