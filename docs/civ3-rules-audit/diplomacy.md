# Diplomacy and trade

Two independent static readings of Conquests agreed on the ordinary trade paths below. Addresses are hexadecimal in the executable identified in [the research guide](../CIV3_EXE_RESEARCH.md). Line numbers refer to the supplied Conquests Civilopedia. The rules live in `crates/civcraft-sim/src/sim/politics/diplomacy`.

## Eligibility

The partner checks at 50b5e0–50b94b call 56d5e0 for the technology ability on either side. The BIQ TECH flags give the corresponding advances. An embassy in either direction suffices for agreements and introductions (lines 1132–54). These checks apply at negotiation time. An advance in the same offer cannot qualify.

| Item | Advance | Flag | Evidence and boundary |
| --- | --- | --- | --- |
| Military Alliance | Writing | 400 | 50b6f0, line 5967. In regular negotiations at least one party must already be at war with the target (50b763–86). |
| Right of Passage | Map Making | 200 | 50b680, line 6047. The general embassy page (1611–16) implies Writing. The explicit advance entry and program agree on Map Making. |
| Mutual Protection | Nationalism | 100 | 50b5e0, line 6426. Duplicate protection is refused. |
| Trade Embargo | Nationalism | 800 | 50b810, line 6426. CivCraft keeps directional embargoes. |
| Communications | Printing Press | 10000 | 50b910, line 6209. The helper omits the embassy test. CivCraft follows the embassy text. |
| World map | Navigation | 8000 | 50b8c0, line 6333. No embassy required. The page does not resolve separate territory maps, so their existing rule remains. |

The meeting screen, proposed terms and accepted treaties use the same advance gates. Existing vassal, peace and contact restrictions still apply. These findings revise the older giver-only and Writing-for-passage assumptions.

## Prices and duration

* The deadline for ongoing clauses is the current turn plus 20 (50d4d0, 50d525–54d, 50d5cd–5f2). For example, a deal signed on turn 45 reaches its deadline on 65. The program dates peace too. That alone gives no evidence of automatic war. CivCraft retains continuing peace.
* Lump gold counts at face value. At 442f45–443068 and 4434aa–53e each gold per turn counts as 18 in either direction. Four per turn therefore scores 72 and still pays 80 over 20 turns. In ordinary evaluation, incoming promises count up to capacity and an outgoing excess vetoes the offer. With net income 10 and one city the AI can promise 8 and values 10 incoming from a similarly placed AI at 144. A human at the same income gets credit for 180. CivCraft uses spare income including active deals in place of 569df0, reserving one plus city count for AI payers. Actual offers still must fit available income.
* At 442f07 and 4433fc, 43a130 prices an introduction for the recipient. Multiply 20 by two plus the introduced civilization's city count plus any positive lead in known advances. Divide by the number of living intermediaries known to both, minimum one, dropping fractions. A six-city nation two advances ahead with two intermediaries is worth 100. The identification of leader offset 1a0 as known advances is inferred from its increment on technology acquisition (56da95).

Tests in `clauses/tests.rs`, `deals/tests.rs` and `needs/tests.rs` exercise both directions, advance boundaries, UI eligibility, and execution.

## Remaining differences

* In a non-peace exchange of promises for immediate value, 443696–714 uses the highest known eligible victim's outstanding breach count (50ad20). One third-party breach multiplies the price by five, taking 80 to 400. A direct victim refuses. CivCraft keeps its distrust veto.
* 443605–637 can adjust outgoing value separately for difficulty, hostility and aggression. Caller flags remain unresolved. The usual comparison at 44376f accepts at break-even, subject to vetoes. CivCraft keeps proactive negotiation policy, pact prices and policy margins. Protection activation, and renewal behavior still need independent confirmation.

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
spares. 0x4435cb–77f does not cap value by ongoing consideration. We
retain the separate distrust veto. Our proposal builder settles any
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
