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
- **Everything else (our choice).** The program names these files but not when
  they play. Each is matched to an event by its file name.

## Behaviour
1. **Music and workers.** The track table above. Clearing forest, jungle or
   marsh uses its own clip and sound, not irrigation's.
2. **Interface and events.** A click makes the sound of what was clicked. A
   screen or popup that opens or closes makes one too, however it was opened,
   unless the same click already made a sound. Wonders, barbarian raids, We
   Love the King Day, new resources, gold and the spaceship have their own.
3. **Ambience and battles.** While the map is open and quiet, a bird, cricket or
   wolf calls every 15 to 40 seconds, chosen by the terrain in the middle of the
   view. In a battle that is shown, both sides make their sounds.

All of it follows the effects volume and mute settings.

## Approach
`GameSound` (`src/client/sound/game_sounds.rs`) lists the sounds. Each has a key
in the audio catalog, so a scenario can replace it in `audio.toml`, and the
effects player that already plays unit sounds plays these. The alternative, a
call to play a file at every button, would have put audio in dozens of screens.
Screen sounds come from comparing the open screen with the last frame's, so new
ways to open a screen need no sound code.

## Not included
- The credits track, which needs a credits screen, and `Grid.wav`, since we have
  no map grid to switch on.
- `EnterTurn.wav`. The original loads it but never plays it: none of the calls
  to the sound function in `Conquests/Civ3Conquests.exe` (0x541d30) passes its
  number, 14. Ending a turn is silent.
- `Arrows`, `Boo`, `Cool` and the six `Quale` files: nothing says what they are
  for.
- Scenario sounds, and sounds of units and features we do not have.
