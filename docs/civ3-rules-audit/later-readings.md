# Later readings

See the paired review of [Updated LAT-19 and AI-07 findings](routine-review.md#disputed-ai-branches).

Two independent readings of the program (`../civ3-evidence/audit30/a`, `b`,
2026-12-16) agreed on these unless noted. Addresses are for the Conquests exe.

## Wealth (LAT-01)

`0x4b7a70` pays the turn's net shields / `shieldCostInGold` (BIQ: 4), or / 2 once an
advance flagged 0x1000 (Economics) is known, and at least 1 if there is any shield.
The stock in the box does not count. Civilopedia `BLDG_Wealth` and `TECH_Economics`
say the same. Example: 13 shields pay 3 gold, 6 with Economics.

## Joining a city (LAT-02)

Test `0x5d0e39`, action `0x5c2320`: the unit has moves and stands in the city, the
city does not need a building to grow (`0x4b8d50`) and its food surplus is not
negative. One citizen of the unit's nationality is added per population point while
there is room; the rest are lost. Civilopedia `PRTO_Settler`, `PRTO_Worker`.
Example: a Settler joining a town of 5 without an Aqueduct makes it 6.

## Advances (LAT-03, LAT-04, LAT-12)

TECH flag 0x400000 (Satellites) marks every tile known (`0x56e1c7`). Flag 0x20000
marks the 19 advances an era does not need: Ironclads has it, Horseback Riding and
Feudalism do not. Flag 0x8000 (Navigation) gates both kinds of map in a deal
(`0x50b8c5`, items at `0x519567`). The Civilopedia names only World maps and states
no condition for Territory maps.

## Units (LAT-05, LAT-06, LAT-09, LAT-11)

A Barricade keeps the Fortress bit of its tile, so a unit on one has a zone of
control (`0x4ae370`).

`0x5dbb50` refuses a ship's step from water to water in the four directions that
cross a corner (E, S, W, N) when neither tile beside the corner is water. The same
test comes before an attack (`0x5c4620`). Example: from (10,10) to (12,10) with land
at (11,9) and (11,11) is refused; one of them water is enough. Unknown tiles do not
close a route in ours.

`0x5c5670` gives a captor a unit without a defense. One that cost citizens comes as
that many Workers. Any other is kept only if the captor's civilization may build the
type and knows its advance (`0x576c60`, called at `0x5c65be`); resources do not
matter. Otherwise it is destroyed. Example: a Cannon taken by a nation without
Metallurgy is gone.

`0x5cae50` adds a disbanded unit's shields to the city it stands in.

## Spaceship and United Nations (LAT-14, LAT-15, LAT-16, LAT-20)

A spaceship part needs the builder's own Apollo Program (`0x576a64`; Civilopedia
`BLDG_Apollo_Project`: "enables the civilization"). Losing the city that has it
closes the parts again.

A computer holding the United Nations calls a vote only if itself and the nations
Gracious towards it are more than half of the living ones (`0x443920`). Example: with
eight nations it needs four friends. A computer votes for the candidate it likes
best, the first of equals, and only if Polite or Gracious (`0x443990`); otherwise it
abstains. Voting leaves out the halving for stronger nations (DIP-06).

The program has no launch order: ten parts win at the end of the round (`0x4fad70`).
The Civilopedia speaks of launching, so ours keeps the order.

## Hidden nationality (LAT-10)

Two units are enemies when their nations are at war or either hides its nationality
(`0x564e30`); in stock only the Privateer does. Attacking with or against one skips the
declaration of war (`0x5c3f50`; Civilopedia `PRTO_Privateer`). A city of a nation at
peace still cannot be attacked (`0x5c48d8`). Example: at peace, a Privateer sinks a
Frigate at sea and the peace holds; the same Frigate in port is safe.

The victim holds one more attack against the owner (DIP-06). Not built: the
Coastal Fortress's shot at a Privateer is unsettled.

Bombarding follows the same rule (`0x5cf9c0`). The stock Privateer has range 0 and
cannot bombard, so only the other half matters: a Privateer that is shelled counts as a
Barbarian (`0x579ff0`), unless an ordinary unit, a city or a structure on its tile gives
its nation away. Ours lets only a person do this, as the readings differ on computers.
In Civ III, shelling the land of a nation at peace starts the war; in ours it has to be
declared first. Example: at peace, a Frigate may shell a lone Privateer, but not one
beside a Galley.

## When moves come back (LAT-13)

A computer's units get their moves back just before it moves (`0x4ff36a`), a person's
only as the person's turn opens, after every computer (`0x4ff135`). Example: Air
Superiority ordered on turn 10 first guards while the computers move after turn 11. A
fighter that fought then has full moves on turn 12.

## Foreign land and border demands (LAT-07, LAT-08)

A unit may enter the land of a nation at peace (`0x5c4620`); only its units and
cities block the way. Peace moves nobody (`0x50c230`).

As its turn begins, a nation counts the units it sees on its land (`0x448650`), when
one side is a person and the other a computer. Two computers never count.

| Unit | On water | On land | Beside one of its cities |
| --- | --- | --- | --- |
| Has attack, defense, bombardment or is nuclear | 32 | 128 | 256 |
| Any other | 4 | 16 | 32 |

A turn without any halves the total. War, peace and signing a Right of Passage clear
it; while one runs, points add up but nothing is asked. Example: one Warrior on open
land gives 128 points a turn. The first turn brings a warning, the fourth reaches 512
and brings the demand to leave or declare war. It returns every turn until answered.

- A warning has no effect, whatever the answer.
- Agreeing to the last demand moves all units there out and clears the points.
- Refusing is the person's own declaration of war. The computer never declares.
- A person may demand the same of a computer from 512 points on (`0x512440`). It
  declares war if it already plans to, or if the roll below succeeds. Otherwise its
  units leave.

The roll (`0x442940`): war if `x >= place of the computer`, with place 1 the strongest.
`x` adds these up:

- the nation's aggression in `conquests.biq` RACE, less 1, plus half the difficulty,
  plus the game's aggression setting, kept within -2 to 2. Least is always -2 and
  Most always 2 (`0x5446f0`);
- less its government's war weariness (0 to 2);
- its attitude: Gracious less the number of living nations, Polite -1, Cautious 0,
  Annoyed 1, Furious plus the number of living nations;
- less the damage it suffered from the person beyond what it dealt, per own city;
- a random number below the person's place.

Units leave for the tile with the lowest score (`0x571790`): the way there in thirds
of a move (100 for each tile of distance if there is none), plus a quarter of the
distance to their nearest city, a hundredfold on another continent. The tile is
unclaimed or their own and holds no foreign unit. Aircraft need a city. A unit without
such a tile is destroyed.

Stand-ins and gaps: "place" ranks by our own nation power, as the program's formula is
not settled. Attitude worsens by 1 to 5 points while units stay (DIP-06).

## Computer Workers (LAT-17, LAT-18)

`0x45ea70` tries the jobs in a fixed order and takes the first it can reach. After the
tiles its cities use and the roads between them, a computer's Worker:

1. founds a colony on a strategic resource its city lacks (`0x460330`). The nation
   needs two cities on that land and the Worker's city a link to the capital. It lays
   the road, builds a Fortress on the site if it may, then the colony;
2. builds a Radar Tower (`0x460864`) on its own tile with the highest score: 1000, plus
   the terrain's and river's defense percent, plus 100 for each tile beside it that is
   not its own, divided by 1 plus 4 for each own tower within three tiles and 1 for
   each at four. Never within two tiles of an own tower (`0x5ead90`);
3. founds a colony on any luxury or strategic resource (`0x460d9c`), the way counting
   one eighth if its city lacks the resource;
4. builds a Fortress, then a Barricade, on its own narrow pass that a unit with the
   Defense role holds (`0x4611ed`);
5. builds a road or railroad on any tile of its land (`0x46154f`);
6. returns to its city and joins it if the food lasts and there is room (`0x461868`).

A narrow pass (`0x5e2420`) has other land or water on at least two separate sides, and
without it the land falls into parts of more than 25 tiles each. Example: a tile that
joins lands of 49 and 49 tiles is a pass; with 9 on one side it is not.

Example: a hill (50) beside three tiles that are not ours scores 1350. With our tower
three tiles away it scores 270.

Ours differs in two ways. Which city tile to improve first still follows our own
valuation. Only one Worker at a time works on a tile. Workers that a person automates
do none of the above except the roads between cities.

## What a computer city builds (LAT-19)

See the [production review](production-and-academy.md#lat-19-production)
for the cheap garrison shortcut, corrected entry point and scoring details.
From `../civ3-evidence/audit31`, topics 2 to 4. `0x42e430` scores every building, then
every unit, the city can order. The highest score wins and a later entry wins a tie.
The scores read the editor's AI tables: each unit's roles, each building's categories
and each nation's "build often" list.

- Units (`0x42f997-0x430e95`, `0x432aaf-0x435716`): the program counts how many of each
  role the city would like less what exists, and scores a type by that number and how
  good it is for the role. While more than one fighter is wanted, nothing but Workers,
  Settlers and naval transports may be wanted more. A landmass of ten tiles or fewer
  trains no Settlers.
- Buildings (`0x430eb2-0x432a9c`): upkeep, culture, output, happiness, defense and
  growth each add to the score. An order that takes longer scores less.
- Each turn, before shields are added (`0x435960`): the city checks built power plants
  against an automatic replacement and sells on a tie or worse. An enemy within three steps, four if the city is empty, makes it
  draft, turn to a fighter and hurry it. Then it hurries an order that would take longer
  than one of the reasons in `hurry_discount.rs` allows.
- War declared (`0x438480`): every city short of wonders and spaceship parts chooses
  again. A fighter begun that needs more than two turns is hurried.
- Wonder lost (`0x4387a0`): the city takes over the dearest wonder of an own city with
  less stored, which then does the same. Otherwise, with eight turns' shields stored, it
  builds the dearest thing it can (`0x438640`), or chooses as usual.

Example: a nation with 10 cities hurries for a reason that needs spare gold only above
160 gold, or 1160 with a Wall Street.

The [follow-up](coverage-review.md#wonders-workers-and-ships) found the
strict AI check for a wonder already ordered or queued by this nation
(AI-04). See also the [production formulas](coverage-review.md#production-decisions).
A threatened city with little stored leaves a wonder for a fighter in Civ 3 too, so
repeated switching under threat is not a fault. After a threat the program calls
`0x4692f0` on the city's fighters. That was first read as an order to fortify, but it
upgrades them (LAT-22, below).

## Defenders a computer city keeps (LAT-21)

Two independent readings agree on the count and the fortify order.

- A Defense unit in its city asks the city whether it is needed (`0x454600`, the
  answer `0x436b70`). Up to the wanted garrison (`0x438d60`) all are.
- Beyond that number, a unit weaker than the best defender the city can build may go.
  Others stay while no more than that number are as strong as the best. With no
  defender to build, all stay.
- Kept units fortify (`0x4562f9`).
- Before asking, a healthy unit that is not alone may take a Leader, Army or Settler
  to escort (`0x450d10`). The capital of a nation with more than two cities, and any
  city whose landmass has an enemy on the nation's own territory (`0x44a3b0`), asks
  first.

Example: a town of five wants two. Of three Spearmen one may go. Of two Spearmen and a
Pikeman, where Pikemen can be built, a Spearman may go and the Pikeman stays.

Approximations: escorts are found as LAT-27 and LAT-28 say, and what a
released unit does is ours.

## Upgrades in a threatened city (LAT-22, UNT-10)

Two independent readings agree.

- After a threatened city has drafted and hurried, it upgrades its Defense units
  (`0x435e70`), then its Offense units (`0x435f84`). Each is tried while the treasury
  covers the ordinary price, with nothing held back.
- A unit needs movement left. One that is not a Defense unit and could still start its
  nation's Golden Age is skipped (`0x4692f0`).
- For everyone, the new type must be one the city could build, so its resources must be
  linked there (`0x4c7c50`, `0x4c7ab0`). Damage does not matter.

Example: on Emperor a Spearman costs 16 and a Pikeman 24, so an upgrade costs
(24 - 16) x 3 / 6 = 4 gold. With 10 gold and three Spearmen, two are upgraded.

## When a computer upgrades units (LAT-23)

Two independent readings agree on `0x447c80`, which runs once a turn for each computer
nation, at war or not, before its units get their movement back (`0x56d350`).

1. Every Defense unit, then every Offense unit, then every ship (naval power, transport,
   carrier, missile transport) is tried, with no gold held back.
2. Then every unit is tried while the treasury is above 16 gold a city, plus 1000 with a
   Wall Street. It is checked before each unit, not against the price.

The conditions for one unit are those of LAT-22. Upgraded units can act that turn.

Example: with three cities, Catapults are upgraded only above 48 gold, but Spearmen
whenever the price can be paid.

This replaces our own rule, which kept upkeep reserves, and the gold put aside for
upgrades in the tax choice.

## What computer nations research (LAT-24)

Two independent readings agree on `0x44b450` (the pick) and `0x44ab10` (the score, in
its second mode; the first is the price of DIP-07). A computer nation chooses when its
project ends, scores every advance it can research now, and keeps the best until it is
learned. Beakers start at 0. It looks at no later goal. Ties go to the first in the BIQ.

1. Start from the points for what the advance brings (the table of DIP-07). Research
   rates some higher: a fighting land unit that needs no resource adds 128 for a
   Militaristic nation and 64 for others, a defender 64 more while the nation has
   none, a naval transport 32 while it has none.
2. Add 256 / the turns it would take (4 to 50; nothing without science), then two rolls
   from 0 to 31.
3. Double for a government, conscription or mobilization. Double for a spaceship part
   while the Space Race is on. Add half if the advance serves something on the nation's
   "build often" list.
4. Divide by the living nations it knows that are researching the advance now, at most 4.
5. Times 1.3, then two thirds for an optional advance that brings no fighter. At least 10.

Philosophy's free advance is the next pick.

Example: Rome on its first turn at one beaker a turn, with a Warrior and no defender.
Bronze Working has 246 points and 5 for speed. With rolls totalling 31 that is 282, half
again for Rome's preferences 423, times 1.3 549. No roll brings it below 488, and Writing
never passes 249.

This replaces the Freeciv wants, and with them our own pulls toward a faith, a wanted
government, Map Making for settlers and the space program. Those systems still act on
what the nation knows.

## Tax and science rates of computer nations (LAT-25)

Two independent readings agree on `0x446ac0` (the rates), `0x447fad` to `0x44804c` (the
disbanding) and `0x50ab90` (the enemies). The rates are set once a turn, just before that
turn's commerce is collected, in steps of a tenth.

1. Science is raised to its floor, from luxury first, then gold: 40% with no enemy, 30%
   with one, 20% with more. Nations at war with it and those it plans to attack count.
2. The reserve is 32 gold a city, plus 1000 with a Wall Street.
   - Nothing to pay at all: all gold goes to science.
   - Treasury above the reserve: one step from gold to science if it earns gold and the
     advance would take more than 4 turns from nothing. A loss is accepted.
   - Otherwise steps from science to gold until it stops losing gold, down to the floor.
3. Luxury moves one step a turn towards a target. The target adds up, for each war, 10% above
   60 and 20% above 120 points of war weariness in a Republic or Feudalism, and 10%, 20%
   and 30% above 30, 60 and 120 in a Democracy. At most 40%. Disorder does not count.
4. With every advance known science stays at 10% and the spending goes to luxury.

Examples. Six cities, 250 gold, 12 gold a turn, 50% science: 60%. A Republic with five
cities, 90 gold, losing 7 a turn at 60% science, with wars at 70 and 35 points and 6 gold a
step: 30% science, 60% gold, 10% luxury.

**Disbanding.** At the start of its turn a computer disbands the unit it would miss least
(the choice of a shortage) when it loses gold, is at peace and plans no war, has no free
support left, taxes more than it researches and its advance takes more than 4 turns. It does so
every fourth turn, or at once if the treasury would run out.

This replaces Freeciv's tax choice, our funding of reserves and wanted purchases, and the
sale of buildings to stay solvent. Computers in Conquests never sell one by choice.

Right after this the same routine disbands outdated units (LAT-31, below). A revolution
changes nothing in it (LAT-37).

## Outdated units of computer nations (LAT-31)

Two independent readings agree on `0x448051` to `0x448489` (`../civ3-evidence/audit36/disband`).
A computer nation with no war and no war planned gives up outdated attackers, then outdated
warships, at the start of its turn. Each half runs while it has more of them than a quarter of
its cities plus one, the oldest first, so several can go in one turn. Money plays no part.

**Attackers** must stand in a city that has the defenders it wants, escorts not counted, and where
no later type of their upgrade line can be built. They go with less than half the attack of the
best attacker the city can build (`0x436740`), or with just half of it and fewer moves.

**Warships** go wherever they are, though one that escorts only in a city, when four times their
attack and defense is less than that of the best warship (`0x436a50`). Only the nation's first city
on a sea of more than 20 tiles that the capital's trade network reaches is asked what it can build.

Armies' members, and units that are invisible, hide their nationality or find hidden ones, stay. So
Privateers, Submarines, Destroyers and AEGIS Cruisers never go.

Examples. One city, so one may stay: of four Warriors with no Iron beside two Spearmen, three go once
Longbowmen can be built (2 x 1 < 4). Horsemen stay (2 x 2 = 4, but faster). A Battleship
is 30, so a Frigate (4 x 4 = 16) goes and an Ironclad (4 x 11 = 44) stays.

**Unit costs and what cities build.** When a computer nation chooses what to build, its unit
costs matter in one place (`0x42e579`, `0x4355af`). A nation that
loses gold, has no free support left and taxes more than it researches builds no unit other
than attackers, defenders and Settlers. Nothing holds those back, so computer nations in Republic
may run short for their units in the original too. Ours already had this rule.

## Where computer nations settle (LAT-26)

Two independent readings agree on the score (`0x444250`), the Settler (`0x4619a0`), the
distance between two Settlers' sites (`0x44f4a0`) and the ship's choice (`0x45cc02`).

**No city** goes on mountains, marsh, a volcano or water, in foreign territory, on a camp or
another nation's building, in the 5 by 5 block round a city, where four tiles of the outer ring
are foreign, or where ten of the 21 tiles are in the area of a city already.

**The score** is 1,000,000 plus:

- for the 21 tiles with every improvement, known or not: 2 for each with 3 food and a
  shield, 1 with 3 food and commerce only, a half with 2 food and something else, a third
  with 1 food and something else, and 1 less for each without food. The centre counts as 2 food;
- 2 less for each tile in the area of a city already, whose own worth does not count;
- a luxury or strategic resource the capital lacks 8 on the nine inner tiles, 4 outside;
  any other 4 and 2. A luxury 1 more, a bonus resource 1. Nothing asks whether it is known;
- 1 for each river tile, 4 for fresh water, 8 for a neighbouring water tile;
- 1 less for each tile with a foreign fighter in sight;
- 8 less for each tile the nearest city is nearer or farther than 5, and 4 less if it is foreign.

Examples. Inland, 21 plain grassland tiles, own city 5 away: 1,000,040; 6 away: 1,000,032. On
the coast of a large sea with a river, centre plains, 8 grassland, plains with wheat, 3
hills, 8 coast, 3 river tiles, own city 6 away: 1,000,031; foreign city: 1,000,027.

**The Settler**, in this order:

1. A nation without a city founds where the Settler stands.
2. With twice the optimal number of cities, or no site anywhere, it joins the city it is in
   or disbands there. Outside a city it goes to one.
3. It chooses afresh every turn: the stored path lasts one activation (`0x4699b3`). Ours
   keeps a claim only while a ship is awaited in a city.
4. The best site within 4 tiles and 4 turns on its own land, 3 and 3 elsewhere. Of equals
   the first in the order of the rings, its own tile before all.
5. A ship, if one can take it. The ship must be undamaged and carry fewer Settlers than half
   its room. It makes for the best shore tile a turn away, else within eight turns, else any.
6. The site on the landmass that costs least to reach.

A site must be 5 tiles from where another of the nation's Settlers is going.

This replaces Freeciv's settler advisor: its want, discount and reserved first tile, and our own
overlap limit, goal government and comparison with terrain work.

Not built:

- 4 more for a chokepoint (bit 23 of the tile, set at `0x5e2b84`), whose meaning is uncertain.
- A ship sails as soon as the Settler is aboard, with its escort if that can board, where the original
  needs a fighter aboard.

## Escorts for Settlers, and Settlers in danger (LAT-27)

Two readings agree (`../civ3-evidence/audit33/escort`, and a check of the addresses below).

**Taking a Settler** (`0x450d10`). The unit is undamaged, has a defense and no hidden
nationality. A Settler on its own tile is taken at once; otherwise the one reached in
fewest turns, four at most, the older of equals. A Settler needs one escort. One already
beside it is kept; one on its way gives way only to a strictly nearer unit.

- A defender in a city asks under the LAT-21 test; outside a city at once.
- An attacker in a city goes only if twice the free defenders, the Armies and the attackers,
  itself included, come to more than two (`0x4529c9`). It asks at once on a landmass without
  an own city (`0x452a7a`), later if its nation has met nobody (`0x453118`, `0x50ab40`), and near the end in any
  case (`0x453d46`).

**Following** (`0x450980`). In a city with no other free defender the escort stays and the
link ends (`0x4507d0`). It boards the Settler's ship if it can. On the Settler's tile it
fortifies; else it walks there. When the Settler steps, an escort beside it with moves and an
attack steps first, and the Settler follows only if that worked (`0x469570`).

**Danger** (`0x461ce3`, scan `0x44b760`). A unit of any other nation with an attack or a
defense within four tiles on the landmass, at war or not, seen or not. Barbarians count,
except a camp with one unit or none.

1. Its own tile is the best site and no nation is near, barbarians aside: it founds.
2. No danger, or an escort beside it that has moves and is healthy (or cannot heal there): on.
3. No escort beside it and danger within three tiles: it flees.
4. Otherwise it drops its site and stays.

A Settler also waits for a wounded escort that can heal there (`0x4506b0`). Without danger it
leaves with no escort.

**Fleeing** (`0x468120`) ends beside an escort or with no danger within four tiles. A Settler in
a city with a defender stays. Otherwise it makes for the cheapest guarded city reached this
turn, then the nearest guarded one past no enemy, then by any way, then any city.

Examples. A city of four with two Spearmen and a Settler: one Spearman goes with it. With one
Spearman the Settler leaves alone. A neighbour's Archer three tiles from a lone Settler turns
it back; four tiles away it only stops it.

Approximations: the ring a fleeing Settler avoids is the eight tiles round a fighter, without the
original's exception for steps that lead away.

This replaces Freeciv's bodyguard request for Settlers, the ship with room for a guard, and our
rule against sites near an enemy.

## Escorts for Leaders, Armies and artillery (LAT-28)

Two readings agree (`../civ3-evidence/audit33/escort`, section 10 for how the units behave, and
a check of the addresses below).

**How many** (`0x44c930`). Shield cost, plus 25 for each unit carried and 8 for each place, over
40, from one to three. Leader, Settler, Catapult, Trebuchet and Cannon 1, Artillery 2, Army 3.

**Who** (`0x450d10`). As LAT-27, with these tests for a charge:

- It lacks escorts on its own tile, and does not defend better than the unit (defense, with the
  fortify bonus, times hit points).
- An Army is no faster than the unit. Artillery is not fortified in a city.
- The fewest turns win; one more turn is accepted for a charge that lacks more escorts.
- With all its escorts bound, only a strictly nearer unit is taken, for the farthest
  (`0x5c15f0`).

**Order.** A defender: Leader, Army, Settler before it counts as garrison (`0x454858`), and
artillery after that (`0x454d02`). An attacker: Leader at once (`0x452a50`), Settlers as in
LAT-27, never Armies or artillery.

**Following** (`0x450980`), for every charge. Before it follows, an escort walks into an enemy
city nobody defends that it reaches this turn (`0x44f660`). On the tile of a charge with no moves
left it pillages what stands there on enemy land (`0x44e110`), else it fortifies. A charge steps
after the first escort whose attack times hit points is more than its own (`0x469570`).

**Leaders** (`0x4622a0`) **and artillery** (`0x457310`) go on only beside an escort that has moves
and is healthy, or cannot heal there. If as many escorts heal there as are sound, they wait
(`0x4506b0`). With an escort that is not ready they stay. With none they flee from a fighter of a
nation at war or barbarians within three tiles, else stay. Artillery flees before it fires and
fires before it waits. A Leader in a city first finishes a build more than ten turns away
(`0x46233b`). A city of more than twelve keeps its only artillery unit, which lets its escorts go
(`0x457458`). **Armies** (`0x457990`) never wait.

Example: two Spearmen stand in a city of four with a Catapult. One is kept, the other goes with
the Catapult. Were there one Spearman, the Catapult would stay and fire from the city.

Four 200-turn games: as many cities (29.9 and 29.4 on average), fewer bombardments (54 and 12),
and shorter runs, as defenders no longer search for a charge every turn.

Attackers as charges are LAT-32, and where a Leader goes is LAT-35.

This replaces Freeciv's bodyguards for these units.

## Attackers and Armies (LAT-29)

Two readings agree (`../civ3-evidence/audit34/attackers`, which has every step, and a check of
the addresses below).

**The city marched on** (`0x44a3b0`, `0x445d70`). One for each landmass where the nation has a
city or an attacker. Candidates are the cities there of nations it is at war with.

- Forces: attack times hit points times 100 over the distance (`civ3_distance`) for each own land
  unit on the landmass, doubled beside the city. Times 9/8 for each luxury or strategic resource
  on its 21 tiles and 5/4 for each working great wonder in it.
- Garrison: defense with the fortify bonus times hit points, with terrain, half the river bonus
  and the city's own bonus, over the hit points of an Elite (5), rounded.
- Score: forces / (garrison + 3). The most wins, the first city on a tie, none at 0.
- Chosen again with a chance of 1 in 6 a turn, and at once on war, peace, or a city taken or razed.

**Odds** (`0x4adf40`). The chance of 1,024 to win every round needed, summed with truncation. No
retreat counts; an Army fights at its average; above 16 hit points both sides are scaled down;
defensive fire that hits at least half the time costs one hit point. Example: strength 300 and
270 with 3 hit points each give 574.

**An attacker** (`0x452860`), until one applies:

1. It has attacked and has no Blitz: retreat. In a city whose garrison (two a defender, one an
   attacker or Army) is 2 or less, or on an own colony, Radar Tower (1) or Airfield (2): stay.
2. Escort a Leader, or a Settler abroad. Join an Army on the tile, the fullest first.
3. In a city: heal any damage; airlift to the own Airport nearest a target city, twice as far from
   a landmass under 21 tiles.
4. Within this turn: an own city with a garrison of 1 or less, an empty enemy city, an empty
   colony, an own structure without a garrison.
5. With no nation met, escort a Settler.
6. Attack. Nearest tiles first to radius 8, the chance plus 64 for a camp, colony or structure and
   128 for a city must reach 256 + 8 x aggression. Then prey that can only bombard counts half,
   and harmless prey a quarter. A later target must score more and be no more turns away; past
   this turn it must be in or beside own land. If the winner is the city marched on it needs
   512 + 8 x aggression.
7. Heal. In danger, or down more than one hit point, go to an own city no more turns away than hit
   points lost; else rest where it heals.
8. Walk to an Army with room. March on the landmass's city. If it is defended and other attackers
   are coming, all of them slower, wait (pillage or fortify); go once another is as near.
9. Pillage. Escort a Settler. Explore, one attacker a landmass in war and two at peace. Attack the
   nearest beatable enemy on the landmass, barbarians only with no city to march on. Go home.

**An Army** (`0x457990`) goes home until full, and after an attack. It stays in a thin city, takes
empty cities, and heals before attacking when down more than a third. It attacks only at
512 + 8 x aggression, marches without waiting, and leaves barbarians alone.

Four 200-turn games: cities 29.4 to 30.3 on average, nations under 10 gold 20% to 10%, empty
cities 1.5% to 0.9%, and one nation conquered where none was before. Cities short of defenders
rose from 16% to 27% in war and from 38% to 43% at peace, since attackers no longer stand in.

Ours, not the program's: the muster before a war; only cities of
nations at war are targets, where the program also counts the nation it means to attack next.
The raider state `0x1e` is LAT-33. Not built: the random last step, which is off by default (`0x578bce`).

This replaces Freeciv's invasion, hunter, counterattack and guard plans for these units on land,
and the owner's rule that an Army defends a city when no one else can.

## Starting positions (MAP-03)

Two readings agree on the order (`0x5feb15`), the passes (`0x5fed15`), the seats (`0x5ff1b8`)
and the first city's units (`0x4b58af`). The score is that of LAT-26 without cities or units,
divided for a site with few land neighbours, no luxury within three tiles, jungle, poor
neighbours or no fresh water (`0x444a18`).

1. Every tile is shuffled and sorted by score, with a generator seeded from the map seed.
2. Eight passes take starts in that order. They drop in turn the luxury share, half the
   landmass size of 75, half the spacing, the coasts for Seafaring nations, the rest of the
   size, the rest of the spacing and the need for a score.
3. The person gets start floor(2n/3) + 1 of n. Seats on one landmass follow each other.
4. A random rival shares the culture group of a nation seated on its landmass, if one is free.
5. A Seafaring nation without a coast swaps with the first seat that has a free one.
6. A nation without a place is left out of the game.
7. A computer nation gets its difficulty units with its first city, not at the start.

Example: inland, 21 plain grassland tiles with a river and no luxury near score 488. With a
luxury at 3 tiles and two bonus grassland neighbours the same site scores 1,000,045.

Over 20 default maps a size, every nation got a place. Passes 0 and 1 fill all seats up to
Standard; on Large 32 of 240 and on Huge 131 of 320 come from passes 2 and 3. Later passes
were never needed. The least distance between two starts on one landmass was 12, 12, 13,
10 and 13 from Tiny to Huge.

Not settled:

- In single player the program compares culture with the wrong memory (`0x5aea1b`). Ours is the
  meant rule, as in its multiplayer code and in the Civilopedia (lines 1185-1186).
- That linked starts are on by default, and the centre tile under an overlay: both medium.
- [First-city combat grants](follow-up.md#added-after-independent-readings)
  now use the two buildable-unit selectors. Empty candidate behavior remains open.

This replaces Freeciv's start scoring, the moving of cramped starts and the sites held back
when villages are placed.

## Civ III's map generator (MAP-02)

Two readings agree on the steps from `0x5fadd0`. They are built as `--map-generator civ3`, and
Genesis stays the default by the owner's choice. Each step has its own generator, seeded from
the map seed.

1. Land: a fractal of 128 by 64 points cut at a percentile for the ocean setting, up to ten
   rounds until the landmasses have the shape asked for (`0x5fc7e0`).
2. Hills, mountains and volcanoes: bands of a second fractal, set by age (`0x5fd560`).
3. Climate: small lots of land each take one biome by latitude, noise and water (`0x6011a0`).
   Forests come from one more fractal.
4. One tile of water on each large landmass whose fields have no lake (`0x5fcf50`).
5. Rivers: from the shore inland, up to 21 edges and three arms at a fork. They never join, and
   end in a mountain (`0x6003d0`).
6. Tundra and shores are smoothed, and no four soils meet (`0x5fb7a0`, `0x5fbb90`).
7. Resources, villages and Bonus Grassland (`0x6020d0`, `0x601fd0`, `0x601ea0`), then the starts
   of MAP-03.

Example: 100 Standard maps on the default settings have 26% land. Of that 12% is hills, 8%
mountains, 15% forest and 8% desert.

Odd, and kept as in the program:

- A map may miss the shape asked for after ten rounds (11 of those 100).
- A river whose mouth lies across the map's seam starts inland (`0x600d2b`), on about one map in
  a hundred.
- The place of a river mouth in its list has little to do with its worth (`0x600a0e`).

Left out, since our maps have no place for them: pine forests, snowcaps, bonus shields under
forest and hills, and the marks of rivers at tile corners. The marks still flood desert.

Not settled:

- No map was compared with one from the real game.
- The rounding of the fractals assumes 53-bit floating point.
- What the program reads beside the first and last row when it forms lots (`0x5fe3bd`).

## Ships, transports and landings (LAT-30)

Two readings agree (`../civ3-evidence/audit35/ships`, which has every step and address).

**Role** (`0x463630`). Warship, transport, carrier or missile ship, in that order. A type with two
has two rows in `conquests.biq`, so each ship is one or the other.

**Order** (`0x44ba90`). Missiles, missile ships, carriers, aircraft, artillery, warships, attackers,
defenders, Armies, the rest, transports. Then everything that can still move goes again.

**Boarding** (`0x44ee40`). An undamaged transport with room, in an own port. Attackers: a Settler is
aboard, or the nation is at war or has chosen a victim. Defenders: a Settler is aboard, or in such
a war fewer defenders than attackers are. Settlers: those aboard fill less than half the room.
Attackers walk at most four turns to a ship, later any distance; Armies and Settlers any distance;
defenders board only where they are.

**A transport** (`0x45c380`), until one applies:

1. Damaged: to the nearest own port.
2. Finish the stored voyage. At its end everybody lands; if one cannot enter or has no moves left,
   nobody does. Landing takes all moves.
3. A Settler and a fighter aboard: the best site on this sea within 1 turn, else 8, else any. All
   aboard must be able to enter the tile.
4. Others aboard: each landmass's weakest enemy city, the least defense that does not round into
   Elite units, and the cheapest coast tile nearest to it that is not enemy held. Double under 21 tiles.
   The cheapest landmass wins.
5. Empty or with nowhere to go: wait in port, unless another transport does on this landmass.
   Else the port with the least (path + 100 / own cities on its landmass), doubled if the capital's
   trade network does not reach it and again if not on the capital's landmass.

Example: a Galleon in port finds landmasses at 27, 15 and 27 thirds of a move with 180, 14 and 60
tiles. They cost 27, 30 and 27; it sails to the first, three turns off.

**Ship escorts** (`0x45a60a`, `0x4505c0`). Transports and Carriers need (cost + 25 for each unit
aboard + 8 for each place) / 40, from 1 to 3: an empty Galley 1, an empty Galleon 2, a full one 3.
A whole warship with defense, neither Invisible nor hiding its nationality, joins one at most four
turns away: first loaded, no faster and not at rest in a city, then empty ones too, then resting
ones, then faster ones. The ship stays while an escort is elsewhere or out of moves. Without one
only those with `requiresEscort` (Transport, Carrier) stay.

**A warship** (`0x45a2e0`), until one applies:

1. Has attacked: stays in a strait, or beside or in range of a target city with own troops near;
   else goes home.
2. Damaged in port: heals. Then it finishes a stored voyage, or escorts.
3. Attacks within 8 tiles with a chance of (256 + 8 x aggression) / 1024, the best score that is no
   more turns away. Past this turn only beside own land. Unarmed prey scores a quarter.
4. Damaged: in danger to the nearest own port, if no more turns away than the damage; else
   the nearest within 4 tiles, or any.
5. Bombards the tile in range worth most.
6. Holds a strait, or goes to the nearest without an armed ship.
7. Blockades a target city with a Harbor and own troops within 3 tiles, one ship to a tile. Not
   if its water opens on another sea or holds a ship not at war with it, its own included.
8. Takes a tile in range of such a city with at most one other bombarding ship.
9. Goes to the nearest Coast tile from which something is worth a shot.
10. Explores: one ship a sea with an enemy or chosen victim, else two.
11. Hunts over the whole sea: a later prey must be no worse and nearer. Barbarians within 4 turns.
12. Goes home.

**A strait** (`0x5e2420`). Of a water tile's four edges at least two are closed, less one for each
pair of them whose shared corner is closed too; and the water on one side, flooding over edges
without the tile, is more than 25 tiles and leaves more than 25.

**What bombardment is worth** (`0x44e330`). ((cost of land units and ships, x10 if lethal), x2 if
one can carry, + cost of aircraft) x bombard / defense. A city adds 1 for size over 1, 1 for a
building, 2 if it is a target with own troops near and a million for a Coastal Fortress, and is
worth at least 10. Empty tiles and cities are worth nothing. Land counts only where the nation
has a target or enemy troops in its borders.

**Carriers** (`0x45e2b0`) and **missile ships** (`0x462a20`) wait for escorts, finish the voyage,
heal, and then go within range of a target. The range is the shortest of any bomber of the nation, or
missile aboard. An empty missile ship goes to a port with Tactical Nukes. One of these with no
target in range boards the first missile ship on its tile with room (`0x4626b0`); an ICBM never
does (`0x462940`). With nothing to do, and no
warship in the nation, either does a warship's work, as an empty transport without a landmass to
wait on does.

See [exploration reset timing](routine-review.md#exploration-reset-timing) for persistence and retries. The
random step, off by default, is left out.

**Foreign waters.** Computer ships pass through those of a nation at peace: of the path search's
flags only `0x20` forbids it (`0x58caf3`), and no ship's search sets it. Ours kept ships out, so
peace could shut them in for the rest of the game.

Ours, not the program's: landings aim only at nations at war, though units also board for a chosen
victim; a war overseas is declared when its countdown ends, without a muster; barbarian ships.
Not settled: whether an upgraded ship keeps its built role (ours does).

This replaces Freeciv's ferries, hunters and bodyguards at sea, our Settler rendezvous, naval
musters, capture chance and reinforcement runs.

## Escorts of attackers, and raiders (LAT-32, LAT-33)

Two readings agree (`audit34`, `audit36/raider`).

**Escorts (`0x455fdb`).** Nearly the last thing a defender does is look for an attacker in need
of an escort: no faster than itself, not harder to kill, not hidden. It takes one on its own tile, else
the nearest within four turns, and the number needed goes by cost as for others. An attacker
never waits for one to come. Before it marches it stays with those beside it that are hurt and
can heal there, if there are as many as sound ones (`0x4506b0`), and pillages meanwhile.

**Raiders (`0x1e`, `0x4688a0`).** On a landmass with a city to march on, an attacker becomes a
raider if its nation has none there (`0x453afb`), a defender if it has fewer than two
(`0x455143`). It stays one from turn to turn and does, each step:

1. Stops in a city that needs it.
2. Takes an undefended city or colony within the turn.
3. Attacks the first enemy within four tiles and one turn that it is certain to beat.
4. Goes to the enemy luxury or strategic resource that is cheapest to reach: on a road,
   supplying a city, visible to both nations, with no foreign fighter on it. A luxury counts
   four times as far.
5. There it pillages. With one hit point left, or nothing to go to, it stops.

It does not heal. Example: Iron 5 moves away is chosen before Wine 2 moves away (8).

In two games of 420 turns, units set out to raid 260 times and reached a resource 55 times. Saves keep the raiders
from layout 0x49.

## Nuclear targets (LAT-34)

Two readings of `0x44e8e0` agree (`audit36/missile-drop`). A city is worth

    2 x citizens + 1 + commerce + 2 x culture a turn + shields

plus 1 for each unit there or beside it that is not hidden from us, and, for each resource on a
road there, its price in a deal over 40 (strategic) or 80 (luxury). SDI Defense halves the sum,
and each of our own people in the city divides it: one by 2, two by 3. It is 0 unless we are at
war or plan one, and if any of the eight tiles around belongs to, or holds, a nation that is not an
enemy, our own included.

A Tactical Nuke takes the best in range and an ICBM the best anywhere, explored or not, and only
of a nation that we would use them on. Computers fire at nothing but cities. Ours: they fire only
once at war. A **missile ship** looks at such nations first and then at any enemy. It stays if a
city is in range; a better city replaces one held only if its station is also cheaper to reach
(`0x462da9`).

This replaces our largest known city and Freeciv's strikes on units.

## Where a Leader goes (LAT-35)

Two readings of `0x4622a0` agree (`audit33`, `audit36/anarchy-leader`). With no own city on the
landmass he is disbanded. In a city with something he may finish, he finishes it. Else, with an
escort, he walks to the own city that is cheapest to reach, the older of two, and keeps to it. The
program means to want a build over ten turns away, but never sets the order it tests, so size
does not matter. Civilopedia: a Military Leader finishes no Great Wonder, so he passes those by.

When no city has work for him, an Army is formed on a landmass of at least 75 tiles that another nation
shares, or an Age of Science is started in the capital. The program has these steps, but its Leaders
never get there, since they may finish anything.

This replaces our search for a wonder, our limit of ten turns and our choice of an Age of
Science.

## Airdrops (LAT-36)

Two readings agree (`audit36/missile-drop`). A person may drop on any tile in range but known
water, or one where a foreign unit is seen. Land never explored is allowed, and whoever comes
down on water is lost.

A computer's attacker drops if it can, before it fills a thin city (`0x452f41`). The tile worth
most wins (`0x44d840`); one held by another nation is worth 0. With a city to march on there, the sum is
1024 over the distance, and 1 for each tile around without a fighter. To it is added 1, with 16 for
a railroad, 8 for a road, 8 for irrigation, 64 for a mine, 32 for an Airfield or Radar Tower, 64
for a colony and 256 for a luxury, all over 8 off enemy land. Example: a mined road tile on enemy
land, with no city marched on, is worth 73 outside a work area and 146 inside.

The strategic resource bonus on an empty tile remains unclear. [Bit 17](production-and-academy.md#demand-and-city-surroundings)
marks city work areas and doubles the improvement subtotal before resources.
The shared drop scorer now applies this multiplier once and omits the unresolved empty-tile bonus. This replaces our drops into own cities and
Freeciv's choice of an empty enemy one.

## Commerce in Anarchy (LAT-37)

Two readings of `0x4b7770` and `0x4b81e2` agree (`audit36/anarchy-leader`). Catastrophic corruption
takes all commerce and shields of every city, the capital's too, so the rates split nothing. The
rates themselves stay, and a computer goes on setting its own. Entertainers (1 luxury) and Tax Collectors
(2 gold) work, deals and interest are paid, and nothing costs upkeep. In the program
Scientists work too. The Civilopedia says that research comes to a halt, so here they
make nothing.

This replaces Freeciv's rule that all commerce is luxury in a revolution.
[Advisor controls and research credit](coverage-review.md#research-and-anarchy)
were checked separately.

## What computers bombard, and artillery (LAT-38)

Two readings of `0x44e330` and `0x457310` agree (`audit37`). Ships, guns and aircraft share the
value under "What bombardment is worth" above (LAT-30), with these points:

- A million is added for a town's Walls if a land unit fires, for a Coastal Fortress if a ship
  does, and nothing for aircraft.
- Without lethal bombardment a unit with one hit point left does not count.
- If nothing on the tile can be hurt, such as a lone Worker, it is worth what can be wrecked
  (`0x44e110`): railroad 64, road 32, irrigation 32, mine 256, Airfield or Radar Tower 128. On a
  road to the enemy's network that doubles, and a visible strategic resource makes it 16 times as
  much, a luxury 8 times.
- A unit counts unless it is Invisible (`0x5ca190`). Fog and exploration are never asked.

Example: a mined road tile with a Worker on it is worth 288, the same tile empty nothing.

**Artillery**, in order:

1. The only gun of a city over twelve lets its escorts go and stays there.
2. Without an escort it flees from enemies within three tiles, else stays. One whose escort
   cannot move stays too. A gun that stays fires at the best tile in range.
3. With one it fires, else goes to the tile cheapest to reach from which it can hit the city
   marched on, and stays there.
4. With no such city it goes home.

A gun that rests in a city is given no escort (LAT-28), and it rests whenever it has none. So
guns built in a city mostly defend it, as in the original.

[LAT-38](follow-up.md#added-after-independent-readings) now doubles works
inside any city work area before road and resource multipliers. The 288
example above is outside all city work areas.

## Cruise Missiles of computer nations (LAT-39)

Two readings of `0x4588f0` and `0x44ed30` agree (`audit37`). The missile never travels. Of the units
it would hit on each tile in range it takes the dearest: its cost, halved for a conscript, doubled
for a veteran, four times for an elite. That must be more than the missile costs, or it stays.
Example: against a missile of 60, a regular of 60 is safe and a veteran of 40 is not. The
program also spares units of the missile's own nationality; our units do not record one.

## Bombers and fighters of computer nations (LAT-40)

Two readings of `0x458a50` and `0x459bb0` agree (`audit37`). Damaged aircraft rest where they are.

**Safe bases.** A city with the defenders it wants (one fewer with no enemy within three tiles), two
at least; a Carrier with room and an escort beside it; an Airfield with two defenders.

**Targets.** The value above over 1 + air defense: 1 for a SAM Battery in the city, 1 for each enemy
fighter on patrol in reach (`0x44d240`). Flak is not considered.

**Bombers**, in order:

1. Within rebase range, the best safe base from which a city can be hit that the nation marches on
   and has troops near. Worth: own cities on that landmass + 2, twice that with an enemy on our land
   there, less the other bombers at the base, 1 at least. Cities first, then Carriers, then
   Airfields. If it is elsewhere it goes there before it bombs.
2. With a target and at a safe base: bombs. Aircraft that can pick their targets do so here, unless
   it is the city marched on.
3. Goes to the safe base nearest an enemy city, with two other bombers at most. Already there, bombs.

**Fighters**, in order:

1. In a safe city where no fighter is on patrol: goes on patrol.
2. Goes to the base worth most: (threat + 1) / (other fighters there + 1). Threat is 16 for each bombing aircraft at
   war that can reach it, 1 for one of a nation we plan to fight (`0x44d0a0`).
3. Bombs, if no more than its patrols threaten the base. Else patrols.

Example: two enemy Bombers reach a base with two other fighters: 33 / 3 = 11.

Computers never fly recon (`0x5d6330` has no such caller). Aircraft move after carriers, fighters
first, then artillery. What has moves left decides again after the land units.

## Helicopters, and defenders by air (LAT-41)

Two readings of `0x45bf00`, `0x44f200` and `0x5d04b0` agree (`audit36`, `audit37`).

**The unit** (BIQ, Civilopedia): an aircraft with one move, range 6, defense 2 and room for three
foot soldiers, who board in a city. Nothing that carries others may ride a Carrier (`0x5d4a05`).

**The drop** (`0x5d04b0`): needs somebody aboard, no Airport. A SAM Battery, anti-air units and
fighters get their chance as against a bomber. Driven off, it loses its turn; shot down, all are
lost. Then each lands as a paratrooper does, without moves, and the Helicopter is at its base with
its move spent. A rebase takes passengers along (`0x5d6060`).

**Boarding by computers** (`0x44f200`): an undamaged attacker or defender, right after the airlift
step, boards the undamaged Helicopter in its city with the most aboard.

**A computer's Helicopter**, until one applies:

1. Damaged: lets everyone off and rests.
2. With passengers: the tile in range worth most to a paratrooper (LAT-36) with no air defense over
   it. Worth 0: none.
3. The safe own city within rebase range that has a city marched on within its range. It stays if it
   is in one. Else the one worth most: 1 + attackers + defenders there, twice with no
   Helicopter there, twice if the city to take is on a landmass of more than 21 tiles. There it lets
   everyone off.
4. Lets everyone off and rests.

Example: 4 defenders, 2 attackers, no Helicopter, a large landmass: 7 * 2 * 2 = 28.

**A computer's defender** (`0x454aa4`), undamaged in a city with an Airport: of the own cities on its
landmass that another nation marches on, with an Airport, it flies to the one with the fewest
land defenders, then the nearest. In such a city already, it stays. Read twice.

## How computers start wars (LAT-42)

Two readings agree on `0x4490f1` to `0x449447`. One turn's rolls, before units move; all must come up:

| When | Chance, 1 in |
| --- | --- |
| Always | Place by power, 1 the strongest |
| Chieftain | 32 |
| Always | 12 - 2 * aggression |
| At war, or a war planned | 16 |
| Anarchy | 8 |
| No capital | Never |
| Under twice the optimal cities, and a free city site on the capital's landmass | 2 |
| A government with war weariness | 2 |
| Attackers < cities / 2, or defenders < cities | 2 |
| Attackers < cities / 2, or defenders < 2 * cities | 2 |
| Attackers < cities, or defenders < 2 * cities | 2 |
| Gold at most 16 * cities, plus 1000 with a Wall Street | 2 |

Then it plans a war on the nation worth most as a target (DIP-06, `0x43b360`). Example: strongest,
aggression 2, peace, 5 cities, 5 attackers, 10 defenders, 200 gold, Monarchy, no room left: 1 in 8 a turn.

- **Plan** (bit `0x20` of `leader+0xeb0`): told to nobody. It stands until the two are at war. Several
  may stand at once.
- **Opening** (`0x5c3f50`, `0x50bbb0`): while it stands, land units treat that nation as an enemy. The
  first to attack, or to enter an empty city, declares war; so does a nuclear strike. Crossing empty
  land does not. Units of hidden nationality, ships and other aircraft open none.
- **Mutual Protection** (`0x5c402e`, `0x50aa39`): partners join when the nation is attacked on its own
  land, and each turn while an enemy's fighting unit stands there. A declaration alone brings in
  nobody.

[Follow-up](three-passes.md#strategy-and-diplomacy) confirmed doubling before
discounts for a human above twice the runner-up's power.
Ours: vassals plan no wars and are no targets of their own masters; who need not answer a Mutual Protection.

## How computers make peace (LAT-43)

Two readings agree. **Worth of peace** (`0x43ac30`), 0 unless at war: 20 times

place by power + 8 * damage suffered / cities of both + their cities / ours, at most 4 + our wars +
war weariness of our government (0 to 2) + for each landmass with a city of ours they march on: 1 if
they stand within two tiles of it, 2 if beside it, else 1 if they have a city there.

Doubled if such a city has no defender and they are beside it, one and a half times if only near.
Then halved if allied with somebody against them, and halved with any Mutual Protection. A peace
treaty on the table is worth that less the other side's own figure (`0x442cd0`).

**Coming to a person** (`0x4494bb`): one roll of 1 in 8 a turn for peace and demands together, not within
32 turns of the last talk. If the person's figure is higher, the computer asks for the gap
(`0x43ee40`), in this order until it is covered:

1. the Workers in the person's capital, if the capitals are linked by trade, each counted twice;
2. one advance, the dearest within the gap, or a first or cheaper one that covers it alone;
3. gold, above 25 rounded up to tens;
4. gold each turn, at 18 for each.

If all that is not enough it does not come. It never offers payment. Example: a gap of 143, a
person with 5000 gold, no Workers or advances to give: 150 gold.

**Refusing to talk** (`0x442c00`), to a person's call as well: the turns left of the cooldown after the
declaration (8 times half the declarations, rounded up) count. Above 4 it refuses. At 4 to 1 it talks
if its excess damage for each of its cities is at least the turns left. At 0 it talks.

Not built: threatening a computer to get peace (`0x512222`), as our screen has no such button.

## Espionage prices and odds (LAT-44)

Two readings agree (`audit38`). **Price** (`0x52df40`): the mission's part, plus distance from our
nearest city times 1, 2 or 3 (city of size up to 6, up to 12, larger), then times
(2 size - n + 1) / (2 size + 1), n our citizens there. The city is the target, else the capital.

| Mission | Part |
| --- | --- |
| Embassy; investigate | 20 + size; 10 size |
| Steal technology | 10 * their advances * the map size's technology rate / 100 |
| World map | (width + height) / 2, width counting both halves of a row |
| Plant a spy; expose | 60; 80 |
| Military plans | 10 * their units |
| Sabotage | 10 * shields stored |
| Propaganda | c = 100 size: c + c/2 * their gold / ours + c * their culture / ours |

Technology, map, plans, sabotage and expose cost 100, 150 or 200% as done immediately, carefully
or safely. Example: a size-8 capital 12 away, 30 advances known, rate 240: 744 gold immediately.

**Chance** (`0x52e1e0`): diplomat 60, spy 75; then -20, 0 or +10 for care, at most 95; then 10 for
a veteran, which Communism's and Fascism's spies are. Planting a spy: 50, plus the 10.

**Outcome**: technology and map work four times in five once the chance is passed, else fail
unnoticed. Plans, sabotage and expose work, and 10%, 20% and 10% of those are traced. Expose
with no spy to find is caught.

Kept as ours: who may run what and what it needs; sabotage empties the shield box (the
Civilopedia; the program halves it); computers act immediately, where Civ III's act carefully.

## How a city splits its commerce (ECO-62)

Two independent readings agree on `0x4b77ec` to `0x4b7906`. After corruption, luxury and
science are each the commerce times the rate, rounded to the nearest whole. If they exceed
it together, luxury gives way. The treasury gets what is left, and buildings multiply after
that. Example: 3 commerce at 50% science gives 2 beakers and 1 gold.

## Attitude and reputation (DIP-06)

Two readings agree; the rules are in [diplomacy.md](diplomacy.md#attitude-dip-06).

Treaty bit 4 remains open. The global `0xa74f84` holds the runner-up. A city
razed is held by its former owner, as the second reading says; the first said the
nation of its people. Not built: a random part of the price, whose caller is unclear;
a city
in a demand, whose worth is unsettled; the wording of near misses (7/8 and 1/2 of the
price). Spying's prices and odds are LAT-44. What starts a
war is LAT-42 and what peace is worth LAT-43. Our Settlers cannot empty a city,
so that case of units used up does not arise.

## Computer Workers (LAT-45)

Two readings agree (`../civ3-evidence/audit39`); the order is in AGENTS.md. The
[follow-up](coverage-review.md#wonders-workers-and-ships) confirms opposing
water checks on assignment and execution. No irrigation chain was added. A Radar Tower stays its own
step and the old narrow-pass rule stays for forts. Specialized automation orders remain only partly traced.

## Spare defenders and air defence (LAT-46, LAT-47)

Batch 40 retains both reports. Batch 41 retains only air-b. The
[follow-up pair](coverage-review.md#spare-defenders-and-aircraft)
independently checked the national threat and SDI counts. A sally wants a chance of 512
of 1,024, plus 8 a point of aggression; a city counts 128 more and works on a tile 64.

The [defender sequence](coverage-review.md#defender-sequence-and-map-queries)
distinguishes the early empty-city choice from reinforcement, and
exploration from the later return home (AI-06 and AI-07). SDI counts
current nuclear orders (AI-05). The exact assignment of guards to
individual structures still needs checking. Freeciv's
bodyguards remain for other units, and its danger score still drives them and the gold
a computer asks its friends for.

## Terrain, founding and ships (2026-12-17)

Two readers compared the tables still taken from Freeciv (`civ3-evidence/audit42`), then
checked each other's single findings. Addresses are in `Civ3Conquests.exe`.

- Plant and clear: ownership test `0x56b5f0`; Engineering from TFRM, checked at `0x56b537`.
- Founding: the tile takes its base terrain (`0x572b61`); on another's land, a war
  confirmation (`0x4e3a54`). Pillage: the same (`0x474032`).
- A sea unit's move onto land is invalid (`0x5dbb50`). See the
  [passenger checks](coverage-review.md#wonders-workers-and-ships) for unloading.
- Hidden Nationality units can pillage without declaring war. See
  `audit42/rules-a/report.md` R3 and `rules-b/report.md` row 5. The
  locked-peace restriction has only one reading in this pair.
- Irrigation water sources `0x5e7890`, `0x603850`. Colony terrain `0x602fc0`.

The [trade readings](diplomacy.md#prices-and-duration) establish a 20-turn
date on peace. The [follow-up](coverage-review.md#peace-war-and-healing)
distinguishes expiry from cancellation, and the declaration scan from
possible relocation. Mixed renegotiation cases still need checking. See
[DIP-13](diplomacy.md#embargo-partners-dip-13) for the mutual embargo commitment
and [DIP-06](diplomacy.md#what-attitude-affects-dip-06) for known reputation costs.
The landmark exemption on founding, blame for involuntary interruptions
and any relocation outside the declaration scan remain open.
