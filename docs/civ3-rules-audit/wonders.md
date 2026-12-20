# Wonders

Readings of the supplied Conquests program, BIQ (`BLDG` records) and Civilopedia.
Rows marked "yes" in the audit come from two independent readings, or from one
reading plus a definite BIQ or Civilopedia statement.

## City effects (WON-01 to 04)

- `doublesResearchOutput` adds 100% to science in the wonder's own city, beside the
  50% of a Library or University (`0x4b7912`): Copernicus, Newton and the SETI
  Program. A Library and SETI give 250%.
- `production` 4 on the Iron Works adds four quarters to the shields
  (`0x4b7664-0x4b768a`). 12 shields with the Iron Works and a Factory make 30.
- Cure for Cancer: `happyAll` 1, one content face in every city, not luxury money.
- A wonder flagged `touristAttraction` adds commerce to its city by its age in years
  (`0x4b76c0`): over 1000 years 2, from 1500 4, 1750 6, 1875 8, 2000 10, 2250 12,
  2500 14. It joins the city's commerce before corruption (`0x4b77ae`) and does not
  ask whether the wonder is obsolete. Civilopedia `GCON_Tourist_Attraction` gives
  the same sums with edges one year off. CivCraft follows the chart
  (lines 2170–76). Ages 1000–1500 give 2, then 4, 6, 8, 10, 12 and 14
  begin at 1501, 1751, 1876, 2001, 2251 and 2501 respectively. Built in 500 BC, it earns 6 in AD 1300.

## Free advances (WON-05, WON-06)

- Theory of Evolution, `0x4b45e1-0x4b4760`, does this twice: start at the advance
  under research, walk the technology list, wrapping, and give the first that can
  be researched.
- Great Library, `0x56e4f0`, walks the list once a turn. An advance must be of an era
  the owner has reached, have its prerequisites known, and be known to two living
  nations the owner has met.

## Free units (WON-07)

`0x4c5d80-0x4c5e60`: the Statue of Zeus and the Knights Templar count to their fifth
turn and then wait there until the wonder's resource is connected, so the unit comes
the turn Ivory is back. The program has no test for a foreign unit in the city. Ours
waits in that case, because a tile holds one nation's units.

## What a small wonder needs (WON-08 to 11)

- Forbidden Palace: at least half the map size's optimal number of cities, rounded
  down (`0x576b99-0x576bc4`): 7, 8, 10, 14 or 18. Civilopedia: ten on a standard map.
- Secret Police HQ: Communism (BIQ `reqGovernment` 3, Civilopedia).
- Strategic Missile Defense: five SAM Batteries (BIQ `numReqBuildings` 5).
- Iron Works: Iron and Coal inside the city radius (BIQ `goodsMustBeInCityRadius`,
  Civilopedia). Ours also asks that both are connected, as for any required resource.

## Culture a turn (WON-12)

BIQ `culture`, which the program reads. The printed manual's figures (p. 147) differed
for nine buildings and are no longer used.

## Not settled

The Great Wall's protection of citizens has no counterpart of its own in the program.
Ours gives it only where the Great Wall acts as Walls.
