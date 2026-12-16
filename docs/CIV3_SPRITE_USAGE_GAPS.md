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

1,483 of 3,620 files are loaded.

## Work items

Claim an item by editing its status in your pull request. Items are independent,
but most of 1–4 touch `src/client/resources/tileset/` and `src/client/maps/world/`.

### 1. Improvements that draw nothing (bug) — done

Airfields use the first two cells, by age, and Outposts the second row of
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
from `popup_textbubble`. The wonder splash is built too (`src/client/screens/wonder_splash.rs`):
40 of the 41 `Wonder Splash` files are used, every picture `PediaIcons.txt` names under
`#WON_SPLASH_BLDG_` plus `wonderBackground`. Conquests' `War Council.pcx` is named by
no entry and no building.

| Folder | Loaded / installed |
| --- | --- |
| Civilopedia | 83 / 997 |
| City View | 0 / 280 |
| PalaceView (will not be built) | 0 / 118 |
| Credits | 0 / 27 |
| Multiplayer | 0 / 14 |
| Replay | 0 / 3 |
| Scenario Mgmt | 0 / 2 |

## Partly used folders

Each folder's unused files were checked on 2026-12-08. The verdicts come from
file names, how the art looks and the code, not from Civ III itself.

### Possible work on screens we have

| Item | Art | What it would add |
| --- | --- | --- |
| City screen | `queuebase`, `ProductionQueueBar` | Closer match to the original production queue; needs a screenshot to confirm |

### Needs a screen first

- Wonders screen: `Advisors/wonders_background`, `wondersBOX*`.
  (`interface/wondersEye` is the wonder splash's zoom-to-city button.)
- Hall of Fame (listed on the title menu, not enabled):
  `Advisors/hall_o_fame_background`.
- City View and Civilopedia: the eye icons and `interface/menuPedia`.

### Unsure

- SpaceShip `cap_*`, `casing_*`, `ship_all`: possibly composite views.
- `VictoryScreen/popup_textbubble`: where Civ III shows it is unknown.
- `interface` frames, and `popupborders` in `Art`: a screenshot
  showing them in use would settle it.
- `Terrain/waterfalls`: when Civ III draws it is unknown.
- `city screen/culture-cityUSE`: a pale copy of the empty culture slot. Civ III
  fills the bar with plain gold, as we do.
- `city screen/ProdButtonLiteUp`: a plain panel. The production button already
  highlights from `ProdButton`.

### Counts

| Folder | Loaded / installed | Why the rest is unused |
| --- | --- | --- |
| leaderheads | 279 / 324 | Charles V is not in the game; the rest are variants (`*_CULTB`, `HA__*`, `heart tiny`) |
| Advisors | 50 / 66 | see the lists above; also Charles V's sheet and other spare controls |
| Flics | 124 / 266 | leader clips other than the forward ones |
| Tech Chooser | 84 / 309 | large versions of the icons we use, and Conquests scenario technologies |
| Terrain | 42 / 60 | landmark, scenario and editor art, plus `waterfalls` (unsure). The game now loads `polarICEcaps-final` when available. This was added after the count. |
| interface | 21 / 32 | see the lists above; mostly frames |
| SpaceShip | 19 / 26 | unsure, above |
| city screen | 14 / 23 | see the first list; also fade bars and `cityicons42x42` |
| loose files in `Art` | 11 / 28 | older title art, palettes and frames |
| VictoryScreen | 10 / 11 | unsure, above |
| Diplomacy | 6 / 7 | `mpcounter` (multiplayer) |
| Animations | 14 / 21 | `Plague` (item 5) and default variants of clips we use |
| WorldSetup, PlayerSetup | 12 / 13 | `CustomLeadButton` (no custom leader screen); counted from `new_game_art.rs`, as no screenshot scene opens these |
| Units | 670 / 903 | see below |

`Cities`, `SmallHeads`, `RankView` and `Espionage` are fully loaded.

40 unit folders are unused: the 32 king units, Holy Relic, Hussar, Inquisitor,
Ninja, Princess, Shogun, The King and WWII Paratrooper. None of them is in the
roster, and every roster unit has an art folder. 53 other unused files sit inside folders in
use.
