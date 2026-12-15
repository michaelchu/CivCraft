# Diplomacy music

Status: implemented (`src/client/sound/audio.rs`). Date: 2026-12-15.

## Intent
Civ III plays a leader's own music during talks. CivCraft kept the campaign track
going. Play the installed `Sounds/Diplomusic` tracks on the diplomacy screen.

## Behaviour
- The track follows the leader we are talking to: their culture group, their age
  (Ancient and Middle Ages are early, Industrial and Modern late), and whether we
  are at war with them.
- It loops while the screen is open, including under a question asked over it.
  Stepping to another leader, or going to war or peace, cross-fades to the new
  track. Leaders who share a track do not restart it.
- The campaign track pauses when the leader's track starts and goes on from the
  same place afterwards. With no track to play, it just keeps playing.
- Both follow the music volume and mute settings.
- A scenario can replace a track in `audio.toml`, with keys such as
  `diplomacy.early.GR.war`.

## Sources and choices
No installed text says when each track plays. The mapping is read from the file
names (`Dip` + culture + `Early`/`Late` + `Peace`/`War`). `AS` is the group the
campaign music calls `OR`, and `Eu` is the late form of `EC`. The age split is our
reading, and so is this: there is no late Greco-Roman track, so those leaders use
the European one.

## Approaches
- **A second music bus (chosen):** pausing the campaign's bus holds its place,
  even in an Ancient intro with the full track queued behind it.
- **The same bus with another cue:** less code, but the campaign track would
  start over after every talk.

## Not included
Campaign track rotation, and victory or credits music.
