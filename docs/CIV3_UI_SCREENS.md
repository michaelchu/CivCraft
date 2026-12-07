# Civilization III screen map

Which art and reference to use when porting each panel. File sizes and layers
are in [CIV3_UI_ART_INDEX.md](CIV3_UI_ART_INDEX.md). To browse the art locally:

```sh
scripts/index-civ3-ui-art.py "$CIVCRAFT_SOURCE_DIR" --gallery /tmp/civ3-ui-art
```

What is still missing or different is listed in
[CIV3_UI_OPEN_ITEMS.md](CIV3_UI_OPEN_ITEMS.md).

Sprite offsets are measured when a screen is built and recorded here then.
Reference links are third-party screenshots of the original game. The owner
confirmed the ones that had been viewed on 2026-12-06; none is copied into this
repository.

## Rules that apply to every screen

- Resolve `Conquests/`, then `civ3PTW/`, then the base game.
- Full screens are 1024x768 and do not scale.
- Names map to icons through `Conquests/Text/PediaIcons.txt`.
- Art may live outside the obvious folder: the science screen's buttons are in
  `Art/Tech Chooser/`, its portraits in `Art/SmallHeads/`.

## Panels

| Panel | Art under `Art/` | Reference |
| --- | --- | --- |
| Science advisor (done) | `Advisors/science_*`, `Advisors/techboxes`, `Tech Chooser/scienceNAV`, `SmallHeads/popupSCIENCE`, `Advisors/dialogbox`, `Advisors/non_required`, `Advisors/advisor_EXIT` | [CivFanatics](https://civfanatics.com/images/civ3/tech%20tree/c3c_ancient.jpg) |
| New game: players (done) | `PlayerSetup/playerSetup`, `PlayerSetup/WhoLeader`, `leaderheads/`, `buttonsFINAL`, `3checkboxes-USE`, `X-o_ALLstates-sprite` | [CivFanatics](https://civfanatics.com/images/civ3/playersetup_img6.jpg) |
| New game: world (done) | `WorldSetup/*`, `buttonsFINAL`, `X-o_ALLstates-sprite` | [CivFanatics](https://civfanatics.com/images/civ3/worldsetup_img7.jpg) |
| City list (done) | `Advisors/domestic`, `Advisors/domestic_icons`, `SmallHeads/popupDOMESTIC`, `SmallHeads/popHeads` | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| Unit list (done) | `Advisors/military`, `SmallHeads/popupMILITARY` | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| Culture advisor (done) | `Advisors/culture`, `Advisors/cultureometer`, `SmallHeads/popupCULTURE` | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| Foreign advisor (done) | `Advisors/foreign`, `Advisors/foreignTAB`, `SmallHeads/popupFOREIGN` | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| Trade advisor (done) | `Advisors/trade`, `SmallHeads/popupTRADE` | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| Advisor switcher (done) | `SmallHeads/advisor_tab` (55x55 at `1+56c, 1+56r`; rows domestic, trade, military, foreign, culture, science) | [Wiki article](https://civilization.fandom.com/wiki/Advisor_(Civ3)) |
| City screen (done) | `city screen/*` (background, CityIcons, buildings-small and -large, ProdButton, ProductionQueueBox, HurryButton, draftButton, cityMgmtButtons, XandView), `SmallHeads/popHeads` | player screenshots |
| Civilopedia | `Civilopedia/`, `Civilopedia/Icons/` | [CivFanatics](https://civfanatics.com/images/civ3/pedia80901.jpg) |
| Standings | `Advisors/demographics`, histograph art | [CivFanatics histograph](https://civfanatics.com/images/civ3/civ3_histo_1.jpg) (no demographics shot) |
| Game over | `VictoryScreen/` | [CivFanatics defeat](https://civfanatics.com/images/civ3/defeat_screen.jpg) (no victory shot) |
| Message history | none of its own; `Advisors/hall_o_fame_background` proposed | none: Civ III has no matching screen that we know of |
| Save and load | `PopUpandMenuBackground`, `popupborders` | none found |

## Measured sprite offsets

Screen positions are in the 1024x768 screen; sheet positions are source pixels.

| Sprite | Layout |
| --- | --- |
| `WorldSetup/landmassWaterlarge` | 300x200 at `1+301c, 1+275r`; rows 80/70/60% water, columns pangaea/continents/archipelago |
| `WorldSetup/landmassWaterSMALL*` | 75x50 at `1+76i, 1`; same order, row by row |
| `WorldSetup/climate`, `temperature`, `age` | large 300x200 at `1+301i, 1`; thumbnails 75x50 at `1+76i, 339`; arid/normal/wet, warm/temperate/cool, 3/4/5 billion |
| `WorldSetup/CLIMTEMPAGEDepress`, `Rollovers` | thumbnails at `x = 1+76i`; rows `y` = 1, 124, 281 |
| World screen slots | large landform `361,84`; thumbnails `150+81i, 290`; setting previews `55+306s, 390`; their thumbnails `+30+81i, 596` |
| Player screen slots | portrait `414,25` (200x240), drawn behind the background's keyed window |
| `3checkboxes-USE` | 15x15 at `x` = 1 (off), 17 (hover), 33 (on) |
| `buttonsFINAL` | round buttons 20x20 at `x` = 1 (off), 22 (hover), 43 (on) |
| `X-o_ALLstates-sprite` | O 19x19 at `x = 1+36n`, X 15x19 at `x = 21+36n`; `n` = normal, hover, pressed |
| City list slots | rows centred on `y = 325+45i`, nine to a screen; column centres 252, 297, 342, 425, 485, 545; slider tracks `y` = 101, 146 from `x` = 572, 17 per 10% |
| `Advisors/domestic_icons` | 23x29 including a 1px frame: food `103,153`, shield `103,201`, coins `172,256`, flask `138,256`, goblet `303,208`, note `101,256` |
| `SmallHeads/popHeads` | 49x49 at `1+50c, 1+50r`; four rows per era (content, happy, angry, unhappy), then entertainer, scientist, taxman rows 16-18 with a column per era |
| City screen slots | 1024x768 centred; map window `0,92` (1024x416); citizens at `y` 448; production button `905,516` (115x95); governor, hurry, draft at `841`, `864`, `887`, `y` 524; queue `815,128` (203x360) |
| `city screen/CityIcons` | 30x30 at `x = 1+31i` |
| `city screen/buildings-small`, `-large` | 32x32 at `32+33c, 32+33r`; 50x40 at `32+51c, 32+41r`; rows from `PediaIcons`, columns by era or culture group |
| Unit list slots | map `80,91` (295x142); count boxes centred on `x` = 462; leader on `x` = 669; armies from `x` = 104 and 562, six rows centred on `y = 381+45i` |
| Culture advisor slots | rows centred on `y = 335+45i`, eight to a screen; column centres 257, 326, 404, 501, 594; city panel `724,245` (262x461) |
| Foreign advisor slots | portraits 114px (`*_all.pcx` at `1+115 era, 1+115 mood`); ring centres in `foreign_list.rs`; treaty box `737,300` |
