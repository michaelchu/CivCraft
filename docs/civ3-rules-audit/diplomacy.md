# Diplomacy and trade

Two independent static readings of Conquests agreed on the ordinary trade paths below. Addresses are hexadecimal in the executable identified in [the research guide](../CIV3_EXE_RESEARCH.md). Line numbers refer to the supplied Conquests Civilopedia. The rules live in `crates/civcraft-sim/src/sim/politics/diplomacy`.

The [negotiation table](routes-prices-and-timers.md#diplomatic-valuations)
combines these values for human proposals and counteroffers. It traces
the ongoing subtotal, reputation check, city restrictions and adviser bands.

See [diplomatic refusals](movement-refusals-and-sync.md#diplomatic-refusals)
for the victim selection, precedence and direct or informed responses.

## Eligibility

The partner checks at 50b5e0–50b94b call 56d5e0 for the technology ability on either side. The BIQ TECH flags give the corresponding advances. An embassy in either direction suffices for agreements and introductions (lines 1132–54). These checks apply at negotiation time. An advance in the same offer cannot qualify.

| Item | Advance | Flag | Evidence and boundary |
| --- | --- | --- | --- |
| Military Alliance | Writing | 400 | 50b6f0, line 5967. In regular negotiations at least one party must already be at war with the target (50b763–86). |
| Right of Passage | Map Making | 200 | 50b680, line 6047. The general embassy page (1611–16) implies Writing. The explicit advance entry and program agree on Map Making. |
| Mutual Protection | Nationalism | 100 | 50b5e0, line 6426. Duplicate protection is refused. |
| Trade Embargo | Nationalism | 800 | 50b810, line 6426. Both partners are bound. |
| Communications | Printing Press | 10000 | 50b910, line 6209. The helper omits the embassy test. CivCraft follows the embassy text. |
| World map | Navigation | 8000 | 50b8c0, line 6333. No embassy required. Territory maps also require Navigation under [LAT-12](later-readings.md#advances-lat-03-lat-04-lat-12). |

The meeting screen, proposed terms and accepted treaties use the same advance gates. Existing vassal, peace and contact restrictions still apply. These findings revise the older giver-only and Writing-for-passage assumptions.

## Embargo partners (DIP-13)

The Conquests Civilopedia, `GCON_Agreements` (local `cp.txt`, lines 1145–46),
commits **both** partners to refrain from trading with the third nation and
from allowing trade with it. Nationalism controls eligibility. The advance
does not determine who is bound.

DIP-13 replaces the giver-only rule. CivCraft keeps the original two
offer lists for bargaining and saves. Active obligations use their union.
If A pays B to embargo C, both A–C and B–C trade are blocked. If A has
the same commitment with D, ending the first deal releases B while A
and D remain bound. A second deal for that target with the same partner
is excluded. Existing alliance and vassal protections apply to both sides.
Transit, treatment of existing trades and the scope of blocked exchanges
remain separate questions.

The [paired checks](coverage-review.md#peace-war-and-healing) found
mutual offers, the 20-turn deadline and the separate war declaration
and blame paths. See [trade records](coverage-review.md#trade-records)
for listing, blocking and export bookkeeping.

## Prices and duration

* The deadline for ongoing clauses is the current turn plus 20 (50d4d0, 50d525–54d, 50d5cd–5f2). For example, a deal signed on turn 45 reaches its deadline on 65. The program dates peace too. That alone gives no evidence of automatic war. CivCraft retains continuing peace.
* Lump gold counts at face value. At 442f45–443068 and 4434aa–53e each gold per turn counts as 18 in either direction. Four per turn therefore scores 72 and still pays 80 over 20 turns. In ordinary evaluation, incoming promises count up to capacity and an outgoing excess vetoes the offer. With net income 10 and one city the AI can promise 8 and values 10 incoming from a similarly placed AI at 144. A human at the same income gets credit for 180. CivCraft uses spare income including active deals in place of 569df0, reserving one plus city count for AI payers. Actual offers still must fit available income.
* At 442f07 and 4433fc, 43a130 prices an introduction for the recipient. Multiply 20 by two plus the introduced civilization's city count plus any positive lead in known advances. Divide by the number of living intermediaries known to both, minimum one, dropping fractions. A six-city nation two advances ahead with two intermediaries is worth 100. The identification of leader offset 1a0 as known advances is inferred from its increment on technology acquisition (56da95).

Tests in `clauses/tests.rs`, `deals/tests.rs` and `needs/tests.rs` exercise both directions, advance boundaries, UI eligibility, and execution.

## Remaining differences

* Protection activation and renewal behavior still need independent confirmation. Prices after attitude and broken deals are under [What attitude affects](#what-attitude-affects-dip-06).

## City valuation (DIP-08)

0x4430a4 and 0x443589 sum both evaluations at 0x43a940–ab1b. For each
party add ten times the sum of squared size and squared own nationals,
100 per luxury or strategic deposit among 21 tiles including the center,
and 200 per actual active Great Wonder. Use that party's advances and
double below twice its optimal city count. Size three, two seller natives,
one buyer native, one Iron and Pyramids give 2 × (130 + 300) plus
2 × (100 + 300) = 1660. No Civilopedia price overrides this rule.

## Workers (DIP-09)

0x4430cc and 0x44359d add both sides at 0x43ab20. PRTO Worker costs
10 shields independent of difficulty. A native sold to a foreign buyer
is worth 10 + 15 = 25, or 100 from an AI. At 0x43ab7f the native share
falls to floor(20/3) = 6 if net income is negative, all free slots used,
research is ordinary, tax exceeds science and the full price exceeds four
turns of output. We use signed last income plus deals and the current
forecast, ignoring stored research. The Civilopedia gives no sale price.

## Map information (DIP-10)

0x44b4b0–752 checks giver knowledge and ownership for Territory. Unknown
water scores one, land four, plus eight for a human receiver if fewer
than two living nations know the land. A correct update of stale overlays
scores two. CivCraft compares remembered improvements, pollution, craters
and villages. Divide by sixteen, minimum one unless zero. Eight exclusive
land tiles cost six to a human or two to an AI. World supersedes Territory
(0x442e99 and 0x443330). Navigation is unchanged. No Civilopedia price
or BIQ override. Custom strategic vetoes are separate from valuation.

## Resource valuation (DIP-11/12)

Normal offers at 0x442f13 and 0x443408 use the recipient's price in
either direction. A supplied copy is worth zero. 0x44343c–4a0 checks
spares. 0x4435cb–77f does not cap value by ongoing consideration. Our proposal builder settles any
remainder after whole GPT in immediate gold, since one GPT scores 18.
Renewal remains open.

The common scarcity term is living nations minus deposits, floored at
zero. The original mask counts barbarians and subtracts one (0x5afb04).
0x43d360 adds one per city plus extra marginal faces from each Marketplace
(0x6828d0). Five cities and two markets gaining a third luxury give seven
points before scarcity. Round half up, then multiply by twenty for 80.

0x43d150 counts TFRM, BLDG and PRTO uses independently of local supply.
Railroad is the sole stock job requiring goods (Iron and Coal). Current
era unlocks add the era index plus one more for a land unit. Multiply by
one plus whole groups of three cities. Add twice scarcity to a positive
value, then multiply by twenty. One Medieval land use among three cities
with scarcity three yields 240. 0x576740 checks empire eligibility,
mobilization, completed wonders and queued unique projects. 0x576c60
checks roster and advance without a local facility or upgrade check.
CivCraft uses its merged PRTO roster and current building catalog. Special
scenario grants and alternate AI-only profiles remain outside this price.
Civilopedia trade entries specify no overriding numerical price.

## Technology valuation (DIP-07, VIL-04)

0x443092, 0x443561 and 0x568294 share the recipient evaluator at
0x44ab10 with both flags clear. Recheck the derived numeric table with
`python3 scripts/civ3_advance_values.py ../source/Conquests/conquests.biq --check`.
Stock TECH and BLDG flavour masks are zero, and no stock TECH disallows
trade. Civilopedia entries name unlocks without assigning gold prices.

Start at 40. Add TECH ability weights, one for required status, one per
job, direct successor and government, 16 per revealed resource and two
per specialist. Buildings add two, Great Wonders four more unless
already built, growth flags four more. Each accessible PRTO adds two.
Offense or defense adds four plus four if resource-free. Missing defense
including production, or missing naval transport, adds four per relevant
unlock. Count raw PRTO profiles for unlocks and CivCraft's merged roles
for held units. Space parts count on the advance and direct successors
when the victory is enabled.

Add the beaker cost using the standard numerator even for computers
(0x576070). Double for government or flags 0x30, again for parts and again
below two contacted knowers. Scale by remaining research for the current
project. Take two thirds, multiply by 1.3, then take two thirds for an
optional advance without an offensive or defensive unlock. Truncate each
step and floor the result at ten. Pottery starts at 44, including Granary
and Map Making. On Standard at Regent with eight nations and one known
supplier the cost is 43. The price is 150 before investment and 80 after
20 bulbs. The former allied discount and third-party premium are removed.
Strategic refusal and negotiation policy remain separate from the quote.
Proactive computer offers estimate the price without access to a human's
research queue. A computer buyer discounts its own progress once.

## Attitude (DIP-06)

Two readings of `0x441ed0` (score), `0x4428b0` (word) and `0x448a8e` (fading) agree. Each
nation keeps these counts about each other one. People's counts fade too, though nobody reads
their score but the United Nations. Barbarians have none.

| What the other did | Points each | At most | Fades 1 in |
| --- | --- | --- | --- |
| Declared war | 4 | | 128 |
| Broke a deal while still owing under it | 4 | 8 | 256 |
| Made a separate peace | 8 | 16 | 512 |
| Attacked from inside our land, by right of passage or after 512 points of trespass | 2 | 4 | 512 |
| Was caught spying | 4 | | 32 |
| Attacked, bombarded or pillaged, also by a unit that hides its nationality | 1 | 10 | 4 |
| Made a demand | 2 | | 64 |
| Gave in to a demand | -1 | | 32 |
| Refused a demand | 1 | | 32 |
| Gave gifts, by value | -1 for 10 | -10 | 10 a turn above 10 |
| Traded | -1 | -1 | 16 |
| Struck us with a nuclear weapon | 32 | | 1024 |
| Struck another nation, we not being at war with one it hit | 16 | | 256 |
| War damage in all; this turn | 1; 1 | 10; 10 | 2; each turn |
| Declined our city | -1 | -10 | 1024 |
| Razed our city, or abandoned one mostly of our people | 16 | | 1024 |
| Let people of ours die, or used them up | 1 | | 128 |
| Ordered us out, or refused to leave | 1 | | 32 |

To these add aggression (-2 to 2) and the present state:

- each of its units that is ours by nationality 1; an alliance against us 10; an embargo 10, in
  war 2; war 5, else units on our land 1, or 5 from 512 points;
- its government: the same as ours and our favorite -5, another than ours 1, the one we shun 5;
- culture under half of ours 1, over twice ours -1; the same culture group -1;
- embassy -2, in war 1; resource trade -5; protection -10; passage -5; each alliance -2;
- each enemy of ours it fights -3 and up to 12 more for harm done there, or embargoes -2;
- what nations we know hold against it: war 2, deals 2, separate peace 3, attack from inside 1,
  razed cities 8, dead people 1, each at most.

In war the score is not below 0. Below 0 it is halved if the other is stronger. The limit is
half the map's width plus height, in Civ III's units. Below a tenth of it: Gracious. Below 0:
Polite. 0: Cautious. Up to a tenth: Annoyed. Above: Furious.

Example: aggression 1, an embassy, one trade and right of passage give 1 - 2 - 1 - 5 = -7,
Polite; towards a stronger nation -3.

## What attitude affects (DIP-06)

*n* is the number of living nations, *P* a nation's place by power (1 the strongest), *A* its
aggression. *Hurt* is the war damage a nation took beyond what it dealt, for each of its cities.
Divisions drop the remainder at each step.

- **Price** (`0x43a000`), outside peace treaties: 100%, plus m = (A + 2) times the difficulty's
  number, plus m times the score over its limit, doubled if above 0.
- **Bad name.** A nation hears of wrongs from any victim it knows and is not at war with
  (`0x50ad20`, `0x50ade0`, `0x50aea0`). Its own count weighs four times, but for broken deals it
  only wins a tie. Who broke deals pays 1 + 4 times the count when paying over time, and the
  victim refuses. Computers offer a deserter no pact or alliance, and nobody passage who struck
  from inside. People pay 1 + 4 times the count, and the victim asks 16 times more for a pact
  or alliance, 256 times more for passage.
- **Pact** (`0x43a1e0`): 20 (n - P + 2), times pacts held squared + 1, times wars squared + 1.
- **Passage** (`0x43a2e0`): 20 ((n + 1 - P) / 4 + 4 cities / distance of capitals + 1), or 0 with
  a pact or a common enemy.
- **Alliance** (`0x43a540`): 20 times e = 2 (n + 1 - P) + 1 + 64 / distance to the target + 0, 1,
  2, 4 or 8 by the word for the target. At war with it, add hurt. Otherwise halve e, and again for
  a resource trade and each common enemy with the target, then as below.
- **War target** (`0x43b090`): 2 (n + 1 - P) + 64 / distance + the same 0 to 8 + 4, 2 or 1 with 0,
  1 or 2 fighting units a city + 1 in Anarchy. Three quarters with a resource trade, two thirds
  for each common enemy, then as below. The highest wins.
- Both then halve if no continent is shared, if the target has a pact, and if it has one with
  us, and divide by 1 + the nations it is allied with us against and by 1 + hurt.
- **Embargo** (`0x43a840`): a quarter of the goods the partner could sell the target, 0 if either
  fights it.
- **Who may be attacked** (`0x43af90`): a person in first place always, others 1 in 1 + 2 for each
  common enemy, a pact and each common alliance. Nobody during a cooldown.
- **Cooldown**: 8 turns after peace. After a declaration, 8 times half the declarations between
  the two, rounded up.
- **Affront** (`0x442940`): a caught spy, a refused demand, a nuclear strike on others or an order
  to leave may bring war; the furious always go to war.
- **Giving in** (`0x442c80`): unless furious, if the budget for that nation exceeds the worth. It
  gains P / (its P + 1) a turn below ten times its cities, or halves each turn if we rank higher,
  share no continent or were hurt less (`0x448d78`).
- **Demands of people** (`0x4494c2`): 1 in 8 a turn, not within 32 turns of the last talk, if P is
  at most twice theirs, hurt is 0, and draws on P, the goodwill and aggression pass. It asks for
  contacts, strategic goods, luxuries, a map and up to 100 gold until worth 20.
- **Between computers** (`0x4401d0`): 1 in 4 a turn for each pair. Passage 1 in 4, a pact 1 in 16
  with fewer than two each, and against each enemy an alliance or an embargo, 1 in 4 each. The
  proposer's value must be at least the other's and at most that plus twice its gold; it pays
  the difference.
- **Peace between computers**: 1 in k - 1, k counting 4 for each alliance in the war, 1 for each
  side below twice its optimal cities, with one war, or in the stronger half, 2 for each side not
  weary or marching on a city of the other, 2 for a shared continent, 1 if neither suffered less
  than half of the other, and both aggressions.
- **Nuclear weapons** (`0x44e8e0`): only at the limit of the score, or on one who has used them.

Example: of eight nations, a pact with the strongest is worth 180 to one with no pact and no war.
