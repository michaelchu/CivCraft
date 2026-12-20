# Main menu music

Status: implemented (`src/client/sound/audio.rs`). Date: 2026-12-15.

## Intent
The main menu has no music of its own: it is silent at launch, and keeps the last
game's track after quitting to it. Play Civ III's menu theme there.

## Behaviour
- `Sounds/Menu/Menu1.mp3` loops on the main menu, its dialogs and the new game
  setup screens. The normal media precedence picks the *Conquests* version.
- It follows the music volume and mute settings, including live changes on the
  Preferences screen.
- It cross-fades into the campaign track when a game starts or loads, and back
  when the player quits to the menu.
- New Game from inside a game also plays it. Backing out restarts the campaign
  track.
- An install without the file stays silent; a scenario can replace it with the
  `menu.main` key in `audio.toml`.

## Approaches
- **One player for menu and campaign (chosen):** it already loads in the
  background, fades and follows the volume settings.
- **A separate menu player:** leaves the campaign player alone, but the two would
  have to be coordinated to cross-fade.

## Needed fix
A cross-fade into an Ancient track dropped the full track queued behind its intro
clips, so music stopped after the intro. Every new game now takes that path.

## Not included
Diplomacy music, campaign track rotation, and victory or credits music.
