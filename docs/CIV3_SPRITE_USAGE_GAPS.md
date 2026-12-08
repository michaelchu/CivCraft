# Civilization III sprite usage gaps

Audit date: 2026-12-07, at `9bf39773`; work items and folder notes updated
through `2eb4ba13`. A work list of installed art that
CivCraft does not load, and of art it asks for but cannot find.

## Method and limits

The loading code in `src/client` and the unit INI files were matched against the
`.pcx` and `.flc` files in a local installation. A file counts once across base,
`civ3PTW` and `Conquests`.

- This is a static reading of the code, not a runtime trace. Treat counts as
  close, not exact.
- `Tech Chooser` counts every indexed advance and building icon, so it is an
  upper bound.
- Sounds, the 1,828 art files outside the `Art` folders (mostly scenario packs)
  and unused cells inside loaded sheets were not audited.
- The suggested source files below are chosen by file name. Open each one and
  check its layout before using it.

About 1,079 of 3,620 files were loaded at the audit. Neither that total nor the
counts below have been redone since, except where a note says so.

## Work items

Claim an item by editing its status in your pull request. Items are independent,
but most of 1–4 touch `src/client/tileset.rs` and `src/client/world/`.

### 1. Improvements that draw nothing (bug) — done

Airstrips and airbases use the first two cells of
`Terrain/x_airfields and detect.pcx` with its shadow file. The installation has
no farmland or oil pictures, so farmland draws as irrigation and oil wells and
platforms draw as the mine. A theme's own image for any of the five still wins.
The `improvements` screenshot scene shows them.

### 2. Villages use the barbarian camp sprite — done

Villages draw from the eight pictures of `Terrain/goodyhuts.pcx`, chosen by
their position.

### 3. City walls and city markers — walls and ruins done, markers open

A walled town (size 6 or less) draws from its culture's `*WALL` sheet, and a
razed or size-1 conquered city leaves `destroy` ruins until a city is founded
there. City banners use the capital star and espionage shield from
`city icons`. Still not loaded from `Cities/`: `airAndHarb` and `barracks`.
A Civ III screenshot is needed to place them.

### 4. Era looks for Workers and Settlers — done

Both take their Modern Times art in the modern era.

### 5. Unused effect animations — open

Under `Animations/`: `Eruption`, `Smolder/volcano smoke`, `Plague`,
`Fireworks`, `Trajectory/*`. Confirm the simulation has a matching event before
wiring one up. `Plague` belongs to Conquests' scenario plagues, which CivCraft
does not have; ordinary disease from terrain uses no animation here.

### 6. Optional unit looks — done

A Worker serving another civilization uses `Units/Enslaved Worker`, and a
Scientific Great Leader uses `Units/SciLeader`, each with its own sounds. The
`special-units` screenshot scene shows them.

### 7. Leader animations — done

The diplomacy leader's face comes from `Art/Flics`, one clip per leader and age,
resting where their attitude falls between pleased and furious. Only the forward
clips are read. The unlettered base-game file is the leader's own age.

## Art for screens that are not built

These follow the screen, not a sprite task. See
[CIV3_UI_OPEN_ITEMS.md](CIV3_UI_OPEN_ITEMS.md). The ranking and end-of-game
screens are now built: all of `RankView` is loaded, and `VictoryScreen` apart
from `popup_textbubble`.

| Folder | Loaded / installed |
| --- | --- |
| Civilopedia | 83 / 997 |
| City View | 0 / 280 |
| PalaceView | 0 / 118 |
| Wonder Splash | 0 / 41 |
| Credits | 0 / 27 |
| Multiplayer | 0 / 14 |
| EraSplash | 0 / 4 |
| Replay | 0 / 3 |
| Scenario Mgmt | 0 / 2 |

## Partly used folders

Advisors, Terrain, interface, city screen and SpaceShip were recounted on
2026-12-08; leaderheads and Units were not.

| Folder | Loaded / installed | Notable unused files |
| --- | --- | --- |
| leaderheads | 31 / 324 at the audit | the end-of-game screens now load mood portraits too; not recounted |
| Advisors | 18 / 66 | `wonders_background`, `hall_o_fame_background`, `*_all`, per-leader advisor sheets |
| Terrain | 42 / 60 | landmark sheets (`l*`, `lm*`), `waterfalls`, `startloc`, `x_victory`, `editfog`, `polarICEcaps-final` (left out on purpose) |
| interface | 20 / 32 | `combotopbar`, `gameend`, `globalwarming`, `menupedia`, `infobox*`, `box trans*`, `camprec`, `wonderseye` |
| city screen | 12 / 23 | fade bars, `cityicons42x42`, `prodbuttonliteup`, `luxuryicons_small`, `popheadhilite`, `ProductionQueueBar`, `queuebase`, `culture-cityuse` |
| SpaceShip | 19 / 26 | `cap_*`, `casing_all`, `casing_front`, `casing_back_topA`/`B`, `ship_all` |
| Units | 641 / 903 | see below |

44 unit folders are unused. Besides those in item 4, they are the king
units, Holy Relic, Hussar, Inquisitor, Ninja, Princess, Shogun, The King and
WWII Paratrooper, none of which is in the roster. Every roster unit has an art
folder.
