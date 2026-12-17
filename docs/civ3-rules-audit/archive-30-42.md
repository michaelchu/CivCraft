# Conquests research archive, batches 30–42

Reviewed 2026-12-17 against [later readings](later-readings.md), the
[rules table](../CIV3_RULES_AUDIT.md) and [project decisions](../../AGENTS.md).
This supplement preserves details the summaries leave out, including where the
reports differ. It records the state of the **archived readings**. The [paired follow-up readings](coverage-review.md)
settle several discrepancies without changing the historical record.

Addresses use the [research guide's Conquests build](../CIV3_EXE_RESEARCH.md).
Source paths below are relative to local, untracked `CivCraft/civ3-evidence/`.
`a:174` under audit31 means `audit31/a/report.md`, line 174. Named folders
likewise refer to `report.md` unless a filename is given. The 34 Markdown
sources here exclude assignment briefs. They include follow-ups and build
notes. File count cannot establish the number or independence of readings.
Examples are arithmetic checks from static research. Historical remarks
about what CivCraft lacked often predate the fixes.

## audit30 · LAT-01–20 and structure transfers

`a:12–378`, `b:5–194` cover movement, capture, technology, structures,
interception, turn order and victory. Their AI survey (`a:380–582`, `b:195–286`)
is superseded in detail by batches 31, 39 and 41.

- The two-flank test at `0x5dbb50` concerns diagonal contact between water
  tiles. City endpoints bypass it. A peace-time blocking occupant check at
  `0x5c4620` uses the first visible unit. This is distinct from crossing a
  political boundary or using another nation's roads.
- In the expulsion search at `0x571790`, an unreachable candidate can use
  100 times distance in place of route cost. Add one quarter of distance to
  the nearest own city, then multiply by 100 for changing landmass. Units
  aboard ships and those of hidden nationality are excluded. No destination
  means removal. This path alone says nothing about expulsion on starting war.
- Border recalculation at `0x5e2e50` distinguishes losing ownership to nobody
  from transfer to a civilization. In the latter case colonies and camps go,
  foreign towers and outposts are destroyed and planes at a foreign Airfield
  move to their owner's nearest city or are lost. The advance field that lets
  the new owner keep the Airfield was inferred to mean Flight.
- Open in these reports: zone-of-control costs in AI paths, the spaceship
  display flag at +0xe55 outside drawing, and whether vote counts include
  the barbarian slot. Border demands are revisited in 31 and patrols in 37/41.

## audit31 · LAT-07–10, LAT-17–23 and city production

`a:17–125,418–593`, `b:5–68,247–384` separate the diplomatic ultimatum,
emergency city orders, normal rush decisions, Worker jobs and hidden
nationality. A demand to leave is distinct from actual relocation. Review
the locked-relation test at `0x5cfc6d` alongside DIP-06 before assigning a
name to bit 4. The production contest has several stages that a single
“built” flag cannot verify.

### Unit demand and quality

Sources `a:126–280`, `b:69–142`. Let N count own cities, C those on the
continent, D defence-role units here, H a veteran-ship building and A a
veteran-aircraft building. Predicates add 1 when true. Divide as integers.
Counts can include orders, especially in the spare-unit calculations.
War tests can include a planned conflict. Role numbers follow PRTO strategy
bits. The following are the archived formulas, with disputes listed below.

| Role | Demand before final adjustments |
| --- | --- |
| 0, attack | Barracks + C (half without rivals) + transport here + barbarian pressure + nearby enemy + sum of Army capacities less one per Army + C each for a target and invasion − continent attackers. Without a buildable defender add C + continent Settlers + 1. |
| 1, defence | Larger of local shortage (`min(missing,2) + desired − D`) and field demand. The latter includes colonies, twice the airfields, towers, Army and escort needs, spare artillery and pressure from invasion or a target, less free defenders. |
| 2–4, artillery, explorer, Army | D ≥ 2. Artillery uses the greater of local deficit and one third C for each of rivals and target, less free artillery. Exploration needs an unexplored continent of ≥75 tiles with no explorer at work. Army demand is 2 if rivals exist and both attacker and defender counts on the continent exceed C. |
| 5–7, cruise, bomber, fighter | D ≥ 2. Metropolis cruise demand is 1 + capital + foreign city on sea − local missiles. Bomber demand is N/2 + A − national bombers. See 41 for fighters. |
| 8–9, warship, air transport | D ≥ 2. With H and foreign port, warship base is N divided by (1 at war or 2 at peace) times (1 for a sea ≥75 tiles or 8 otherwise) **in the denominator**, plus 1, less warships there. The additional transport and carrier count is disputed. Air transport is N/16 + A − national air transports. |
| 10, naval transport | Sea ≥75 tiles. D must exceed 1 in war, with a transport on that sea, or with ≥14 nearby free tiles. Otherwise D must exceed 0. Main sea base is 1 + (H ? N/4 : 0), plus N for the first transport, plus a disputed 2, less transports there. Other seas use H − transports there. |
| 11, carrier | D ≥ 2, sea ≥75, foreign port, H and more aircraft in roles 6 and 7 than four per carrier. Main sea N/8 + 1, other sea N/16, less carriers there. |
| 12, Worker | `5*C/4 − continent Workers`, plus 2 if none, 1 for no link to the capital with C > 1, and a tile term. Requires protection, work, no local Worker or order, no nearby enemy, at most N/8 in production, and either multiple cities or no Worker nationally. |
| 13, Settler | Local site gives 6 in peace or 3 in war, otherwise 1. Add 1 each at 7 and 28 nearby free tiles and for a transport here. Subtract continent Settlers. Gates include continent >10 tiles, escorts, space somewhere, city plus Settler count below twice optimal and the order cap below. |
| 14–19 | D ≥ 2. Leader, flag and king get 1 each. Main-sea tactical and national strategic nuclear targets use `min(N,max(human maximum,N/8+1))` less corresponding holdings. Tactical missiles also require a suitable sea and none locally. Missile transport with H uses sea tactical missiles less missile transports. See 41 for counting uncertainty. |

If no warship is buildable, add one quarter warship demand plus the negative
parts of roles 10, 11 and 17 to **each** of those three roles. When neither
fighter role 0 nor 1 reaches 1, a coin toss sets one to 1. Examples for
role 10 with eight cities, a Harbor and no ships are 11 before the site
bonus and 13 after it, versus 1 on a secondary sea.

At `0x432aaf–0x435018`, sum positive demand times quality over a unit's
roles. Normalize attack, defence and bombard separately against buildable
maxima (minimum 1) per domain. A weighted term such as 7D means truncate
`7 * defence / best defence`. Below, D denotes defence strength only.

| Role | Weighted strength and constant, before movement, abilities and other terms |
| --- | --- |
| Attack, defence, explorer | 7A + 3D + 5, 3A + 7D + 6, 3A + 7D + 9 |
| Artillery, cruise, bomber | 7B + 3D + 6, 8B + 2D + 7, 7B + 3D + 5 |
| Fighter, warship | 7A + 2D + B + 6, 4A + 3D + 3B + 4 |
| Air transport, naval transports and carrier | 10D + 8, 7D + 2A + B + 5. Transport capacity does not enter this quality term. |

For a basic 1/2 Spearman with one move and maxima 2/2, defence quality is
7 + 1 + 1 + 6 = 15. Demand 4 gives 60. Positive scores gain
`1 + rand(9) + rand(9)` (1–17). The delay rule below matters before
multipliers. A population-cost unit at or below its cost in citizens needs
two extra food, one with a Granary or culture level 1. At equal size retain
7/8 of the score, below it retain 3/4. Build Often multiplies by 2 with
three cities or more and by 5/4 otherwise. Build Never requires all
categories. Later entries win a tie, including a unit tying a building.

### Building values and ordering

`a:281–417`, `b:146–245`. At `0x430fb4` a wonder granting an improvement
uses the granted improvement's effects. For example, the Pyramids initially
score as a Granary. Preserve the distinction between the granted effects
and the candidate's own cost, traits and wonder status.

- Research in progress with positive science adds twice net commerce above
  minimum research time, otherwise half. Luxury adds
  `(luxury tenths * net commerce + 5)/10`. Tax adds net commerce with a
  positive rate, quadrupled under the poverty test. Corruption relief adds
  twice the sum of waste and corruption.
- A growth enabler needed now adds 128. Where growth already needs no
  building, a Granary adds 16 for one food surplus or 4 for more. Each
  extra face from luxury trade adds 4.
- After the random term, a granted building scales by at least one, otherwise
  half the affected city count. First local culture from an ordinary building
  in a defended city adds 64, reduced to 8 with rivals and war. A safe
  capital with N ≥ 3 and D ≥ 2 skips delay for a wonder and doubles in peace.
  A safe Great Wonder that never expires gets 3/2. Before a Golden Age,
  N ≥ 3 and D ≥ 2 permit another 3/2 per matching trait, truncating each time.
- For competing plants compare production, then lower upkeep, then lower
  pollution. An improvement granting units adds their value times 8 with
  resources or 1 without, divided by at least one turn between grants.
  The second reader's Ancient Cavalry example gives `40 * 8 / 5 = 64`.

### Where the archived readings conflict

The final column describes the checked-out [city choice implementation](../../crates/civcraft-sim/src/sim/agents/city_choice.rs)
and its submodules. Implementation choices do not corroborate a reading.

| Stock location | Archived disagreement | CivCraft at review |
| --- | --- | --- |
| `0x43025a` | A:175 says no site, A:197–199 says the same positive site bit as B:98. Verify the branch polarity and what defines the main sea. | `wants.rs` uses a site anywhere and N below twice optimal. |
| `0x4304e5` | A:180–181 says a citizen works the tile. B:100 says inside a city area. | Check worked and workable separately. |
| `0x4306cf` | A:184 uses max, B:101 min of N/2 and the peace/war limit 3/1. At N=4 in peace these give 3 or 2. | `wanted_settlers` uses max. |
| `0x430d69` | A:194 caps all other roles, B:104 exempts Worker and Settler when max(attack, defence) > 1. | `cap_wants` also exempts naval transport. |
| `0x435169`, `0x432425–0x4325f7` | A:238,379 divides remaining shields by twice output. B:128,224 doubles whole remaining turns. At 20 remaining and 5 per turn the deductions are 2 and 8. | `order_delay` uses 2 in the example. |
| `0x432844`, `0x43288b` | A:388–390 applies low production and missing-defender suppression to ordinary buildings and allows growth with surplus >1. B:229–230 applies suppression to wonders and allows a Granary with surplus ≤1. | `buildings.rs` uses wonders and ≤1 with border radius other than 1. |
| `0x42da80` | A:256–258 tries defence first. B:84 allows cheaper offence to beat defence. | Distinguish an empty new city's emergency choice from regular scoring. |

Other differences include whether warships count unescorted vessels again
or vessels in cities, the tactical missile threshold on secondary seas,
and which expenses trigger the unit poverty veto. The [follow-up](routine-review.md#disputed-ai-branches) resolves these three questions. A [later review](production-and-academy.md) covers the broader LAT-19 contest.

## audit32 · LAT-24–26 and LAT-31

- `research:37–169,261–273` distinguishes research, trade and deal calls.
  On Standard Monarch, Egypt with 20 beakers per turn, draws 10 and 20,
  and two known competitors researching Republic scores Republic 101 and
  Literature 128. Without those competitors Republic reaches 202. Open
  inputs include whether role counts contain orders, duplicate PRTO records,
  self-contact and the barbarian slot in the living mask.
- `budget:124–277` separates the voluntary disband pass from insolvency.
  In peace, six cities without Wall Street reserve 192 gold. With 250 gold,
  +12 income and nine research turns left, 0/5/5 luxury/science/tax can
  become 0/6/4. A small ensuing deficit can persist above reserve. The rate
  clamp at `0x56c410` matters for the loop that raises science to its floor.
  Batch 36 extends the voluntary disband read.
- `site:42–227` gives tile bit 23 a +4 at `0x444250`. “Chokepoint” is an
  interpretation. One example scores 1,000,031 beside an own city, 1,000,027
  beside a foreign one. The extra capacity case at `0x44f07f–0x44f0ca`,
  centre overlay terrain and path flags 0x400/0x20/1 need separate checks.

## audit33 · LAT-27–28

`escort:253–285,291–410` distinguishes assigning a guard, following the
charge and deciding who steps first. In a peaceful size-four non-capital,
two Spearmen and a new Settler on one tile leave one guard behind. The
Settler's computed `30/40` truncates to zero but is clamped to one escort.
The first eligible Spearman can lead the step. Check landmass danger flag
refresh, the nonzero return codes of `0x5c7a40`, and the unidentified score
`0x44dc40`. Calling it an enslavement score was withdrawn. Later attacker,
Leader, raider and artillery reads are in 34, 36 and 37.

## audit34 · LAT-29

`attackers:117–162` separates three target searches. At `0x445d70` sum
`attack * HP * 100 / distance` for own uncarried land units on the
landmass off the target, doubling adjacent contributions. Multiply by 9/8
per strategic or luxury resource in the city area and 5/4 per active
Great Wonder. Divide by 3 plus the adjusted defender total. That total
uses fortified strength, terrain, half the river bonus and buildings, then
rounded division by what appears to be elite HP. A strict comparison keeps
the lower city index on ties. `0x44a6f0` instead minimizes defence before
that HP division. Gap filling at `0x44f660` and related calls can prefer an
own city over an undefended enemy one. Do not apply one target ranking to
all three searches.

## audit35 · DIP-06, GOV-09, AI-01, MAP-02–03 and LAT-30

- `attitude:173–228`, `attitude/second-reading.md:11–83,131–276` and
  `attitude/BUILD.md`: the second comparison identifies flavour matching
  at `0x442850` in mutual protection pricing. A taken colony, tower, outpost
  or Airfield contributes 2 to counter 13, pillaging 1. Furious computers
  withhold peace-time proposals to one another, with separate peace talks.
  Trace treaty bit 4 writers at `0x50ca73, 0x50cb6c, 0x50d2de, 0x50d303`
  and the comparison nation at `0xa74f84`. GOV-09's three-turn threshold
  remains a CivCraft choice. War weariness overthrow is a separate path.
- `government/SPEC.md:1–43` extends audit14. High weariness governments
  are barred at average weariness ≥90. Per wartime opponent the strict
  thresholds >30, >60 and >120 deduct 2, 4 and 8 times the city count
  respectively, doubled at weariness level 2. Favourite and shunned
  multipliers account for the score's sign. The first maximum wins.
  `0x568c20` selects again at the end of Anarchy.
- `geography:274–286`, `geography/second-reading.md:126–155`: age labels
  0/1/2 correspond to 3/4/5 billion. Random generation uses fill 13,
  below the landmark-setting range. The corrected scratch generator changed
  resource placement from 158 to 191 in the reported 20-seed comparison.
  No stock saved map was compared. Float precision and polar row temporary
  values at `0x5fdf10` remain sources of uncertainty.
- `starts:170–187`: the single-player culture lookup appears to read before
  the first RACE record. The contents and default option are uncertain.
  A multiplayer rule cannot settle the single-player result.
- `ships:198–219`, `ships/second-reading.md:9–78`: the strait test counts
  edges and subtracts closed corners before flooding. A visible armed ship
  of any owner blocks the station search. The candidate must be unowned,
  own or hostile. Sea exploration resets and scenario bonuses remain open.
  The missile ship's `0x44e8e0` score was revisited in 36.

## audit36 · LAT-31–37

- `anarchy-leader:14–28,73–84,173–195`: a revolution leaves rates in
  place. The archived button read at `0x52c120–0x52c2db` only established
  a rate cap. It did not trace the screen callers. With ten commerce and
  one specialist of each basic kind, the program's example produces
  1 luxury, 3 science and 2 gold despite total corruption. Civilopedia
  precedence removes that science in CivCraft. The Leader's movement and
  use start separately at `0x4622a0`.
- `disband:125–172`: nine peaceful cities with no war plan leave a threshold
  of three offensive units. With six attackers, no upgrade path and enough
  guards, attack 6 can be culled against a buildable 16 since 12 < 16.
  The insolvency call at `0x448043` and war-plan lifetime remain separate.
- `raider:120–129,161–219`: a linked strategic resource at path cost 21
  beats a luxury at 9 because the latter costs 36 after weighting. The
  arrival test for pillaging is separate. A linked road and mine score
  `(32 + 256) * 2 * 16 = 9,216`.
- `missile-drop:9–85,173–180`: tactical launches scan rings, ICBMs city
  indices. Both require a positive score with flag 1. A missile ship's
  second pass can therefore approach a city its weapon refuses. Resource
  use counts, the zero-distance case at `0x44d968`, and interception
  beyond the drop search remain uncertain.

## audit37 · LAT-38–41

`air-artillery-a-report.md:1–13` is a short helper list. The detailed
account is `air-artillery-b:16–26,144–166`. A usable city at `0x436d50`
needs free defenders at least `max(2, wanted)` with an armed enemy within
three rings, otherwise `max(2, wanted − 1)`. A carrier needs a free place
and a linked escort present. The first report values an armed missile
target at half cost for conscripts, twice for veteran and four times for
elite, rejecting values no greater than the missile's own cost. The second
report describes up to 257 attempts after a refused bombardment without an
ordinary example reaching that branch. Treat that as a possible edge path.
Use 41 to distinguish detectability from map visibility.

## audit38 · LAT-44

`spy-a:12–26,59–61`, `spy-b:25–34,47–50`. The AI mission roll at
`0x446f60` is separate from success. At `0x52df40`, add nearest-city
distance weighted 1/2/3 by size band, then multiply by
`(2*population − own nationals + 1)/(2*population + 1)`. For a size-eight
embassy at distance 12, 52 becomes 45 with two own nationals. The safety
multipliers apply to theft, maps, plans, sabotage and exposure. Open points
include zero actor gold or culture in propaganda pricing, the exact garrison
filter, mission menu preconditions and AI frequency. Preserve the custom
espionage decision. Reader B records seeing an earlier propaganda summary
in `FIELDS.md` before reading the code. Do not count this as a blind
check of the overlapping propaganda conclusions.

## audit39 · LAT-45 and LAT-50

`worker-a:7–28,58–73`, `worker-b:15,34–61,121–138`, `planting.md:1–12`.
At `0x437d60` score finished yields, truncating after each addition of
5.6 food points per food, 4.4 per shield and 1 per commerce. Thus 2/1/2
scores 17 and 1/3/1 scores 19. First eligible pollution takes precedence.
Doubling the score for bringing water to a dry city is distinct from
starting a chain of irrigation. B finds a state 0x14 entry at `0x45f2a2`
with food surplus ≤1 and other gates. A suspects its handler `0x464750`
exits immediately. Check both entry and execution.

The tile search passes a Worker to `0x437630`, suppressing planting. The
on-tile call at `0x45f4fe` can pass null. Tundra alone improves from 3 to
4 in that comparison. The Civilopedia restricts planting to Grassland and
Plains, which both tie at 4 and fail the food tiebreak. This explains
CivCraft's no-planting outcome. Remaining leads include Road To `0x464410`,
colony `0x464550`, clear-only automation, reconsideration during work and
captured Workers.

## audit40 · LAT-46

`defence-a:122–137,174–180`, `defence-b:80–100,131–137`. The eight-ring
scan at `0x454d0f` compares odds plus 128 for a city and 64 for a tile
test against `512 + 8 * aggression`. At aggression 1 an open-field 520
qualifies, at 2 it fails. A leaves the +64 object unidentified and describes
nearest turns then best score. B calls it a tile building and requires
strictly better score with no extra turns. A later nearer but lower-scoring
target would distinguish these rules. Also check exploration before return,
unguarded structures, the empty-city three-turn path and unit iteration.

## audit41 · LAT-47

`air-b:1–109` is the only saved report in this batch. `air-a/` is empty.
The summary in [later readings](later-readings.md) records two readers.
The folder alone cannot reproduce both. Compare batches 31 and 37 for
overlapping helper reads.

| Routine | Quantity and use |
| --- | --- |
| `0x44d0a0` | Base threat adds 16 per detectable bombarding aircraft in range at war or 1 for a planned enemy. Two at war give 32. |
| `0x44d240` | Target protection counts covering hostile interceptors and an active air-defence city. Two interceptors plus a protected city reduce a value of 100 to 25. |
| `0x44bd40` | National threat T counts each detectable wartime bombarding aircraft reaching any own city once, including fighters with bombard strength. A building with AirPower gains `8 + min(T,16)`. |
| `0x4300a5` | Fighter demand is the larger of local capacity less local fighters and T + Airport − spare fighters. Capacity is one above town size, zero otherwise. Spare includes units outside cities plus local excess including orders. |
| `0x431ba7` | SDI gains `16 * (1 + cities/4 + largest human tactical count + largest human ICBM count)`. Nine cities and maxima 2 and 1 give 96. |

Unresolved in this archive: whether the second per-type count at Leader
+0x15f4 includes orders, whether carried aircraft enter the base count,
the precise airfield list and any virtual calls to the anti-air strength
helper. Failure to find a direct caller cannot exclude indirect calls.

## audit42 · LAT-48–57 and diplomacy leads

`rules-a:8–68,84–91`, `rules-b:7–56,70–101`. The second round shared
questions about single findings. Keep its checks distinct from blind reads.

- Clearing restores the underlying terrain. The twelve scenario maps in B
  contain Forest over 4,709 Grassland, 869 Plains and 32 Tundra tiles.
  All 830 Jungle and 287 Marsh tiles observed had Grassland underneath.
  Landmark handling at founding remains inferred.
- `0x5e7890` accepts a river touching this tile, a lake of at most 20 tiles
  on or adjacent to it, adjacent irrigation or a neighbouring city supplied
  by one of those sources. One city passes water on. A chain of dry cities
  does not. Electricity bypasses the water check.
- A Hidden Nationality unit can pillage without declaring war. A reports
  that locked peace blocks ordinary pillage and the computer requires war.
  Keep the ordinary ship attack rejection separate from a loaded transport's
  passenger result 0x0d at `0x5c4a5c`. A stopped before following that result.
- Peace renegotiation text cannot establish a 20-turn enforcement rule.
  Check embargo direction, breach reputation, units inside borders when
  war starts and Right of Passage healing independently. Batch 42 did not
  rederive disease, volcano or pollution chances. Their existing evidence
  remains in the relevant topic documents.
