# Era splash

Status: implemented (`src/client/screens/era_splash.rs`). Date: 2026-12-08.

## Intent
Show Civ III's era splash when the player enters a new era. Its art is installed
and unused (`CIV3_SPRITE_USAGE_GAPS.md`).

## Look
As in the owner's screenshot of the original: a parchment popup over the map.

- The 640x480 `Art/EraSplash` picture, with a narrow margin.
- Below it, `TECH_NEW_ERA1` or `TECH_NEW_ERA2` from `script.txt`.
- Two radio choices from `labels.txt`: "What's the big picture?" and
  "Great, let's play the game." (selected at first).
- O and X buttons at the bottom right.

## Behaviour
- Opens when the human player's era rises to Middle Ages, Industrial Age or
  Modern Times, after turn animations and other popups.
- The previous era's picture cross-fades into the new one over about 2 seconds.
- `Conquests/sounds/Era Change.wav` plays once on opening.
- O or Enter confirms the selected choice. X or Escape closes.
- "What's the big picture?" opens the science advisor.
- Loading a save or starting in a later era shows nothing.

## Constraints
- The client notices the change by comparing the era it already reads for music.
  No new sim event or save field.

## Approaches
- **Client compares eras (chosen):** smallest change.
- **New sim presentation event:** like We Love the King Day, but more plumbing
  for no visible difference.

## Our own choices, to note in `CIV3_UI_OPEN_ITEMS.md`
The cross-fade and its length, the sound's use, and what the first choice opens
are not checked against the original.

## Left to the builder
Which of the two lines is shown, filling `$TITLE0`, `$RULER_TITLE0` and
`$WISEMEN1`, and scaling in small windows.

## Not included
Wonder splashes and the `Morph*.wav` sounds.
