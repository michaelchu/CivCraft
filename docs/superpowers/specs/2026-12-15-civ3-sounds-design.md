# The rest of Civ III's sounds

Status: implemented. Date: 2026-12-15.

## Intent
The owner asked for every Civ III sound that applies to our game to be used. An
audit of the 2,754 installed sound files found 71 that apply and were silent, and
campaign music that differed from the original's. Owner go-ahead: "do all three
steps".

## Sources
- **Music (definite).** `Conquests/Civ3Conquests.exe` holds the campaign track
  table, by era and culture group: American leaders hear the Middle Eastern
  Industrial track, and the Modern tracks are Techno Mix, Nightengale, Stars,
  Modern and Smash for American, European, Greco-Roman, Middle Eastern and
  Asian leaders. The files `AncMEa` to `AncMEj` are one ten-part intro.
- **Worker sounds (definite).** `Worker.INI` has `FOREST` and `JUNGLE` actions.
  Marsh uses `JUNGLE`, since clearing either is the one "Clear Wetlands" job
  (Civilopedia `TFRM_Clear_Wetlands`).
- **Interface, event and ambience sounds (definite).** `Conquests/Civ3Conquests.exe`
  loads 63 sounds into a numbered table (0x540d00) and plays them through one
  function (0x541d30), which has 217 callers. The screen each caller belongs to
  comes from the art and `script.txt` names it uses. An earlier version guessed
  from the file names and was often wrong.
- **Unit sounds (definite).** In an `.amb` file a track selects a program by
  number, and the program names the key map with the WAV. Pairing tracks with
  key maps by position gets 16 of the 419 installed files wrong.

## Behaviour
1. **Music and workers.** The track table above. Clearing forest, jungle or
   marsh uses its own clip and sound, not irrigation's.
2. **Interface and events**, as the original plays them:

   | Sound | When |
   | --- | --- |
   | `PaperTurn` | an advisor or full-page screen opens or closes; a diplomacy reply |
   | `PopupAdvisor`, `PopupInfo` | a popup with or without an advisor opens |
   | `PopupConsole` | a message is said over the map |
   | `Button OK`, `ButtonCancelX` | a popup's O and X; leaving the city screen |
   | `Green Button` | a unit order button |
   | `Grid` | the pointer moves onto another advisor row or list entry |
   | `Select2`, `Cool` | a drop-down list opens; an entry is picked |
   | `SelectText` | an advance or an entry of the map's menu is picked |
   | `Button1` | the Science Advisor's era arrows |
   | `SliderDown` | a tax or science rate changes, either way |
   | `SliderUp`, `SliderDown` | the next or previous city's screen |
   | `resources` | a tile of the city screen is clicked |
   | `Ring2`, `Arrows` | a leader is added to the Foreign Advisor; the table is cleared |
   | `MorphText` | a leader's or advisor's words change |
   | `BagOMoney`, `Hut` | a village with gold, or a dispersed camp; any other village |
   | `Wonder`, `Era Change` | a wonder splash; both for a new era |
   | `SpaceFadeOut`, `SpaceFadeIn` | the pointer reaches or leaves a spaceship part |
   | `Buzzer` | launching an unfinished spaceship |

   The main menu, opening a city and ending a turn are silent, and so, by the
   owner's choice, is opening the terrain popup from the map's menu. Religion,
   espionage and other screens of our own borrow from the nearest original one.
   Where we have one control for several of the original's, or the caller's
   purpose was only inferred (`Arrows`, the drop-down lists), the match is ours.
3. **Ambience and battles.** One of the eight animals calls every 30 to 60
   seconds, whatever the terrain. In a battle that is shown, both sides make
   their sounds.

All of it follows the effects volume and mute settings.

## Approach
`GameSound` (`src/client/sound/game_sounds.rs`) lists the sounds. Each has a key
in the audio catalog, so a scenario can replace it in `audio.toml`, and the
effects player that already plays unit sounds plays these. The alternative, a
call to play a file at every button, would have put audio in dozens of screens.
Screen sounds come from comparing the open screen with the last frame's, so new
ways to open a screen need no sound code.

## Not included
- The credits track, which needs a credits screen.
- Loaded but never played by the original: `EnterTurn`, `Mouseover1`,
  `Barbarian Raid`, `QualeLight2` and `Sacrifice_Gulp`.
- Played only for things we do not have: the painted city view (`City View`;
  the owner asked for it to go, 2026-12-15), the palace (`MorphBuilding`,
  `SelectImprovement`), `Window Up` and `Window Dwn` (a city screen panel),
  `military` (an attack out of view, multiplayer only), `Sacrifice` and `Boo`,
  `Enslave Unit` and `Enslave Ship`, `Tick2`, and the other `Quale` files.
- `City Fortress`, a city firing at a passing unit. Our zones of control roll
  that shot, but the map does not show it.
- The small random pitch and stereo changes the original gives some sounds.
- Scenario sounds.
