# Later readings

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
abstains. Our attitude comes from our own trust scale, not the program's points.

The program has no launch order: ten parts win at the end of the round (`0x4fad70`).
The Civilopedia speaks of launching, so ours keeps the order.

## Hidden nationality (LAT-10)

Two units are enemies when their nations are at war or either hides its nationality
(`0x564e30`); in stock only the Privateer does. Attacking with or against one skips the
declaration of war (`0x5c3f50`; Civilopedia `PRTO_Privateer`). A city of a nation at
peace still cannot be attacked (`0x5c48d8`). Example: at peace, a Privateer sinks a
Frigate at sea and the peace holds; the same Frigate in port is safe.

Not built: the program also adds 1 to the victim's grievance, worth at most 10
attitude points, and our trust scale has no agreed equivalent (DIP-06). The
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
not settled. The program also worsens attitude by 1 to 5 points while units stay; our
trust scale has no agreed equivalent (DIP-06).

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
