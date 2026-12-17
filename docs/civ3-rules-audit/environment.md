# Environment, first contact and sight

Two independent readings agree on every number below unless noted. The raw
reports are in `civ3-evidence/audit28` outside Git. Nothing was observed in a
running game. Paths start at `crates/civcraft-sim/src/sim`.

## Global warming (ENV-01)

`0x4fd670`, from `0x4fdc0c`. T = pollution points of all cities + N², where N
counts nuclear weapons used and meltdowns so far (`0xa74e90`) and never falls.
Polluted tiles are not counted. A = map tiles. Each turn makes T/10 + 1 tries
(`0x4fdca0`). Each needs rand(A) < T (`0x4fdcca`) and then picks one random tile.
Grassland becomes Plains, Plains become Desert, and Forest and Jungle become the
land beneath them (`0x5f92b0`). Others, Marsh included, do not change. Irrigation
and mines go (`0x4fde4c`). A nuclear weapon also degrades its nine tiles at once
(`0x5c31b9–0x5c323d`). The sun shows levels at T > 0, A/4 and A/2. No nuclear
winter was found. Example: 60 points, N = 5 and 5,000 tiles give T = 85, nine
tries at 1.7%.

One reader found that `0x5e4e20` reverts most changes of base terrain. Civilopedia
1595–1597 promises all three changes and outranks that.

Built in `environment/climate.rs`. An intercepted weapon does not count. We do not
draw the sun.

## Volcanoes (ENV-02)

`0x4fd670–0x4fdbf8`. An idle volcano becomes active when rand(5000) is below the
years passed, at most 50. A single year is left to the next turn, so at one year
a turn the step runs every second turn with two years. One in four erupts at the
next step without smoke. The rest smoke for 2, 3 or 4 steps, equally likely
(`0x4fdaca`).

Lava tries the eight neighbours in order at 15% each, 25% beside one already
struck, and stops after three (`0x4fd94a`, `0x4fd9f4`, `0x4fda63`). None is
possible and water uses up a strike. The volcano's own tile is always struck. A
struck land tile loses its improvements and units and is polluted, and a city
there is razed at any size (`0x4fd330`, `0x4fd4de`, script `VLC_KILLS_CITY`).
Example: 0, 1, 2 or 3 neighbours in 27, 32, 23 and 17% of eruptions, 1.31 on
average. Not settled: whether a colony survives lava. Ours is lost with its tile's
other works. Civilopedia 412–423 agrees on the uncertain warning and the pollution.

## Nuclear Plant meltdown (ENV-03)

`0x4bb970`. One chance in ten each turn while the city is in disorder
(`0x4bb9fa`). It loses half its citizens, rounded down, and the land on its
neighbouring tiles is polluted. No building, unit or improvement is lost. Example:
size 13 becomes 7. Both the program and CivCraft use the prior
disorder flag. A city entering disorder gets no roll yet. A city leaving
it is still eligible. See `military/nuclear.rs` and `urban/cities/production.rs`. Civilopedia 4557 gives no odds.

## Disease (ENV-04)

Cities, `0x4bb590`: each worked Flood Plain, Jungle or Marsh tile, the centre
included, strikes at (size + 1)/512, from BIQ TERR disease strength 50
(`0x4bb848`). The first strike ends the turn's rolls. Size 1 is immune. One
citizen dies, and another the next turn without a roll. After that the sickness
goes on with chance (size + 1)/128 (`0x4bb636`). Example: size 6 with two such
tiles has a 2.7% risk a turn.

Units, `0x5d68f4`: one in 1,000 a turn while fortified, ashore and without a
population cost. The program tests Jungle only. Civilopedia 1117–1120 names
military units and all three terrains and outranks it. We also spare units in a
city, which the program does not test. The program ends Flood Plain disease at
technology index 8, Writing; the Civilopedia (1121, 6525) says Sanitation, which
we use.

## Wall Street (ENV-05)

`0x56ca88–0x56cabc`: min(50, treasury / 20) on the treasury the turn opens with,
before per-turn deals and city income. Five Stock Exchanges are needed to build it
(BIQ, Civilopedia 5722–5723), and neither reading found a recount at payment.
Example: 400 gold pays 20 whatever the cities then earn.

## First contact (ENV-06)

`0x5674c0`, run as each nation's turn opens. Nations meet when one of their units
is in sight, or one of ours is in or beside their territory
(`0x56768e–0x567726`). Hidden nationality units and undetected submarines do not
count, and seeing a city alone does not either. Between a person and a computer
only the person's view is used. They meet at peace; only barbarians begin at war
(`0x57449f–0x5744d2`).

Two small differences are deliberate. We check at every change of sight, not once
a turn. Either side's view counts between a person and a computer too, because
unmet nations count as at war here and could otherwise be struck before they met.

## Sight (ENV-07)

`0x5c8ad0`, with the mask built at `0x5e5980`. Every unit sees one step. Radar
units and Armies see two, unblocked. A fortified or sentried ship sees water of
its own body at three. Otherwise a tile two steps away is seen past the tile
straight ahead, or one turned a single direction (tables `0x68d648` and
`0x68d66c`), when that tile

- is water, or
- is not a Mountain or Volcano, and the viewer or the target stands on one, or
- is not Mountain, Volcano, Hills, Forest or Jungle, and the viewer or the target
  stands on Hills.

So a tile straight ahead has one tile to look past and any other has two. Marsh
does not block. Example: from flat land, a Mountain behind a Forest is seen and
Hills behind a Forest are not.

Owned land lights itself and one ring beyond (`0x5e3041–0x5e30e7`), which
confirms our border sight. No separate sight of a city was found. A Radar Tower
sees two steps (`0x5ead90`) and a colony (`0x5e9e70`) or Airfield (`0x5ea2e0`) one,
unblocked and for its owner only. The program gives an
Outpost one step, two on Hills and three on Mountains (`0x5ea800`). The
Civilopedia (`TFRM_Outpost`) says 2, 3 and 4, and outranks it.

Built in `environment/sight.rs`. The bonuses for a Fortress with Astronomy and for
an Airbase had no Civ III source and are gone.

## ENV-08: Airfields and Outposts

Read twice from the program. A Worker builds an Airfield (Flight) or an Outpost
(Masonry) for one work point times the terrain's movement cost and is used up (`0x5c20e0`,
`0x5c2240`), on neutral or own land (`0x56b030`). An Outpost may stand on Marsh,
neither on Volcano. The owner is stored with the structure.

- **Border:** when the land becomes another nation's (`0x5e2e50`), aircraft on an
  Airfield fly to the old owner's nearest city or are lost. The Airfield passes to
  the new owner if it knows Flight, or is destroyed. An Outpost or Radar Tower is
  destroyed.
- **Entry:** another nation's unit does the same, at war or not (`0x5cc4c0`).
- **Picture:** an Outpost follows its owner's age, Ancient, Medieval, then
  Industrial onwards (`0x4cc140`). An Airfield changes in the Modern Times
  (`0x4cbf80`).

Worked example: your Fighter stands on your Airfield when a border covers it. If
the new owner knows Flight it has an Airfield, and your Fighter is in your nearest
city. The Civilopedia lets an Airfield share its tile with roads only, where the
program replaces what is there after asking; the Civilopedia outranks.

The [paired follow-up](follow-up.md#what-the-readings-settle-without-a-gameplay-change)
confirms a neutral owner skips local cleanup. Later cleanup is unverified.
