# Era Splash Implementation Plan

**Status: shipped.** The splash is in `src/client/screens/era_splash.rs`; this plan is kept as a decision record.

**Spec:** `docs/superpowers/specs/2026-12-08-era-splash-design.md`

**Architecture:** `src/client/era_splash.rs` (now `src/client/screens/era_splash.rs`) compares the player's era with the
last one seen and draws the popup. No sim rules or save fields change.

## Task 1: State and behaviour
Tests first, in `era_splash.rs`:
- no splash for the era the game was opened in;
- an advance opens it once, from the old era to the new, "play" selected;
- two eras at once make one splash;
- it waits for an open screen;
- Escape closes; Enter on "big picture" opens research.

## Task 2: Art, text, sound
Load the four pictures and two lines; labels 176 and 177; play
`Sounds/Era Change.wav` through the effects player.

## Task 3: Draw, review scene, docs
Add the `era-splash` UI review scene, check its screenshots, and update the
sprite gap and open items docs.

## Review focus
Loaded late-era saves, small windows, closing mid-fade, muted effects,
a splash arriving with a We Love the King Day report.
