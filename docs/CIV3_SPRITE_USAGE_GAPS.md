# Civilization III sprite usage gaps

Audit date: 2026-12-07, at `9bf39773`. A work list of installed art that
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

About 1,079 of 3,620 files are loaded.

## Work items

Claim an item by editing its status in your pull request. Items are independent,
but most of 1–4 touch `src/client/tileset.rs` and `src/client/world/`.

### 1. Improvements that draw nothing (bug) — open

`OPTIONAL_IMPROVEMENTS` in `src/client/tileset.rs` asks for `Terrain/farmland`,
`oil-well`, `oil-platform`, `airstrip` and `airbase`. None is in the
installation, so `draw_optional_improvement` returns `false` and
`src/client/world/painter.rs` ignores it.

- Farmland also suppresses the irrigation under it.
- An oil well also suppresses the mine.
- Oil platform, airstrip and airbase tiles show no improvement.

Candidate art: `Terrain/x_airfields and detect.pcx` (and its `_shadow` file)
for airstrip and airbase. No dedicated farmland or oil file was identified;
choose a visible fallback. Keep theme overrides for these roles working.

Done when each of the five is visible on the map.

### 2. Villages use the barbarian camp sprite — open

`painter.rs` draws `tile.hut` with `TerrainBuilding::BarbarianCamp`.
`Terrain/goodyhuts.pcx` is never loaded.

### 3. City walls and city markers — open

Not loaded from `Cities/`: `AMERWALL`, `ASIANWALL`, `EUROWALL`, `MIDEASTWALL`,
`ROMANWALL`, `airAndHarb`, `barracks`, `destroy`, `city icons`.

### 4. Era looks for Workers and Settlers — open

`Units/Worker Modern Times` and `Units/Settler Modern Times` are unused.
`unit_art` in `src/rules/native/bindings.rs` already lists per-era folders for
Leader and Army.

### 5. Unused effect animations — open

Under `Animations/`: `Eruption`, `Smolder/volcano smoke`, `Plague`,
`Fireworks`, `Trajectory/*`. Confirm the simulation has a matching event before
wiring one up.

### 6. Optional unit looks — needs an owner decision

`Units/Enslaved Worker` (captured workers) and `Units/SciLeader`.

## Art for screens that are not built

These follow the screen, not a sprite task. See
[CIV3_UI_OPEN_ITEMS.md](CIV3_UI_OPEN_ITEMS.md).

| Folder | Loaded / installed |
| --- | --- |
| Civilopedia | 83 / 997 |
| City View | 0 / 280 |
| Flics | 0 / 266 |
| PalaceView | 0 / 118 |
| Wonder Splash | 0 / 41 |
| Credits | 0 / 27 |
| RankView | 0 / 20 |
| Multiplayer | 0 / 14 |
| VictoryScreen | 0 / 11 |
| EraSplash | 0 / 4 |
| Replay | 0 / 3 |
| Scenario Mgmt | 0 / 2 |

## Partly used folders

| Folder | Loaded / installed | Notable unused files |
| --- | --- | --- |
| leaderheads | 31 / 324 | only still portraits are shown |
| Advisors | 16 / 66 | `demographics`, `wonders_background`, `hall_o_fame_background`, `*_all`, per-leader advisor sheets |
| Terrain | 39 / 60 | landmark sheets (`l*`, `lm*`), `waterfalls`, `startloc`, `x_victory`, `editfog`, `polarICEcaps-final` (left out on purpose) |
| interface | 19 / 32 | `combobuttons`, `combotopbar`, `gameend`, `globalwarming`, `menupedia`, `infobox*`, `box trans*`, `camprec`, `wonderseye` |
| city screen | 11 / 23 | fade bars, `governorback`, `luxuryicons_small`, `popheadhilite`, `ProductionQueueBar`, `queuebase`, `culture-cityuse` |
| SpaceShip | 19 / 26 | `cap_*`, `casing_all`, `casing_front`, `casing_back_topA`/`B`, `ship_all` |
| Units | 641 / 903 | see below |

44 unit folders are unused. Besides those in items 4 and 6, they are the king
units, Holy Relic, Hussar, Inquisitor, Ninja, Princess, Shogun, The King and
WWII Paratrooper, none of which is in the roster. Every roster unit has an art
folder.
