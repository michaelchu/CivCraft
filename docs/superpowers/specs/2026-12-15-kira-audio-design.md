# Kira audio

Status: implemented (`src/client/sound/mixer.rs`). Date: 2026-12-15.

## Intent
Play all sound through the Kira library instead of Macroquad's audio, so fades,
mixing, streaming and decoding are not ours to maintain. Diplomacy music needs
the campaign track to pause and resume, which Macroquad's audio cannot do.

## Behaviour
Same tracks, cues, fades and volume settings as before, except:

- Muting effects silences those already playing, not only new ones.
- Music is streamed from disk instead of decoded whole into memory.

## Parts
- `sound/mixer.rs` opens the device and gives each player a bus (a Kira track)
  with its own volume. Without a device the game runs silently.
- The music player picks and loads tracks; Kira fades them. An Ancient intro and
  its full track are started together, the second delayed by the first's length.
- The unit sound worker still reads `.amb` timing. Its cues are handed to Kira
  with a delay instead of being polled each frame.
  Skipping turn playback stops the ones that have not started.
- Track choice, the audio catalog and `audio.toml` are unchanged.

## Approaches
- **All audio on Kira (chosen):** one audio system; `symphonia` and `lewton`
  stop being direct dependencies.
- **Music only:** not possible. Macroquad's audio and Kira each link ALSA on
  Linux, and Cargo allows one copy per build.
- **Keep Macroquad audio:** no dependency, but fades and decoding stay ours and
  nothing can pause.

## Checked first
Kira decoded 2,328 of the 2,329 sounds in a Civ III install, each within 0.05
seconds of the old decoder's length. The other, `HussarVictory.wav`, is damaged
and failed in both.

## Not included
Diplomacy music, which will pause the campaign's track.
