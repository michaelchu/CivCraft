# Civilization III sprite usage gaps

Counted 2026-12-08. A work list of installed art that CivCraft does not load,
and of art it asks for but cannot find.

## Method and limits

Run the screenshot mode with `CIVCRAFT_MEDIA_TRACE=1` and keep its error output.
It logs every file the game resolves. Those paths were matched against the
`.pcx` and `.flc` files in the `Art` folders of a local installation. A file
counts once across base, `civ3PTW` and `Conquests`.

- "Loaded" means the game asked for the file while starting or while drawing
  those scenes. A file that is only requested in play outside them would be
  missed, and a requested file is not proof that it is drawn.
- Sounds, art outside the `Art` folders (mostly scenario packs) and unused cells
  inside loaded sheets were not audited.
- The suggested source files below are chosen by file name. Open each one and
  check its layout before using it.

1,478 of 3,620 files are loaded.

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

### 3. City walls and city markers — done

A walled town (size 6 or less) draws from its culture's `*WALL` sheet, and a
razed or size-1 conquered city leaves `destroy` ruins until a city is founded
there. City banners use the capital star and espionage shield from
`city icons`. A city with a Harbor, Barracks or Airport wears that marker from
`airAndHarb` or `barracks` beside it, placed from Civ III screenshots.

### 4. Era looks for Workers and Settlers — done

Both take their Modern Times art in the modern era.

### 5. Unused effect animations — done except Plague

`Trajectory` is done: a bombarding unit's shot on a unit plays one of the four
hit clips, taking turns, or `miss` on land and `water miss` at sea, with its
sound. Shots at city buildings, population and tile improvements play the same
clips on the target tile. `Fireworks` repeats over each of the player's cities holding We Love the
King Day. Its start and end each get a pop-up, with the view on that city.
`Eruption` plays when a volcano erupts, and `Smolder/volcano smoke` over one
giving warning. Still unused under `Animations/`: `Plague`.
`Plague` belongs to Conquests' scenario plagues, which CivCraft does not have;
ordinary disease from terrain uses no animation here.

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
| PalaceView (will not be built) | 0 / 118 |
| Wonder Splash | 0 / 41 |
| Credits | 0 / 27 |
| Multiplayer | 0 / 14 |
| EraSplash | 0 / 4 |
| Replay | 0 / 3 |
| Scenario Mgmt | 0 / 2 |

## Partly used folders

| Folder | Loaded / installed | Notable unused files |
| --- | --- | --- |
| leaderheads | 279 / 324 | `*_CULTB`, Hannibal's `HA__*` set, most of Charles V's victory pictures, the `heart tiny` ones |
| Advisors | 48 / 66 | `wonders_background`, `wondersbox*`, `hall_o_fame_background`, `militarynav`, `domestic*` buttons, Charles V's advisor sheet |
| Flics | 124 / 266 | leader clips other than the forward ones |
| Tech Chooser | 84 / 309 | no gap: the large version of each technology icon we use, and Conquests scenario technologies |
| Terrain | 42 / 60 | landmark sheets (`l*`, `lm*`), `waterfalls`, `startloc`, `x_victory`, `editfog`, `polarICEcaps-final` (left out on purpose) |
| interface | 20 / 32 | `combotopbar`, `gameend`, `globalwarming`, `menupedia`, `infobox*`, `box trans*`, `camprec`, `wonderseye` |
| SpaceShip | 19 / 26 | `cap_*`, `casing_all`, `casing_front`, `casing_back_topA`/`B`, `ship_all` |
| city screen | 12 / 23 | fade bars, `cityicons42x42`, `prodbuttonliteup`, `luxuryicons_small`, `popheadhilite`, `ProductionQueueBar`, `queuebase`, `culture-cityuse` |
| loose files in `Art` | 10 / 28 | title screens, `cursor`, `popupborders`, `progressbar`, `tileinfo` |
| VictoryScreen | 10 / 11 | `popup_textbubble` |
| Diplomacy | 6 / 7 | `mpcounter` |
| Animations | 14 / 21 | item 5, and the default bomb, disorder, SAM and SDI clips |
| WorldSetup, PlayerSetup | 12 / 13 | `CustomLeadButton` (no custom leader screen); counted from `new_game_art.rs`, as no screenshot scene opens these |
| Units | 670 / 903 | see below |

`Cities`, `SmallHeads`, `RankView` and `Espionage` are fully loaded.

40 unit folders are unused: the 32 king units, Holy Relic, Hussar, Inquisitor,
Ninja, Princess, Shogun, The King and WWII Paratrooper. None of them is in the
roster, and every roster unit has an art folder.
