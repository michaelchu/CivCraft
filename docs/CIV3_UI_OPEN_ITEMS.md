# Civilization III UI: open items

What the ported screens still lack or do differently, to be cleaned up later.
Screen art and layout are in [CIV3_UI_SCREENS.md](CIV3_UI_SCREENS.md). Update
this file in the pull request that opens or closes an item.

## Missing game rules

The screen cannot match until the simulation has these.

- Right of Passage, Mutual Protection, Military Alliance and Trade Embargo now
  exist in the simulation and on the table. The Foreign Advisor still shows only
  war, peace (including ceasefire and armistice) and alliance, and one line for
  each pair; it has no passage, protection or embargo columns yet.
- Diplomacy screen: the advisor's other news pop-ups; leader animations (a still
  portrait is shown). The new groups' icons are guessed rows of
  `diplo_icons.pcx` (1 alliances, 2 embargoes, 4 contacts) and unchecked.
- The AI answers these clauses but does not propose them. The Trade Advisor does
  not yet give Civ III's advice to sign an embargo (`TRADEADVICEEMBARGO` in
  `script.txt`).
- Vassalage is not in Civ III; kept for now.
- Culture recorded per building. The Cultural Advisor shows each building's
  culture per turn where Civ III shows its accumulated value.

## Not built yet

- The Civilopedia button does nothing, and Retire is greyed for want of a score
  screen.
- Civilopedia, standings, game over, message history, save and load.
- Setup screens: keyboard navigation.

## Differences from Civ III

- City screen: the draft button does nothing (no draft rule) and the eye button
  is not drawn; no founding date, corruption or waste icons, strategic resource
  counts, or upkeep and culture per improvement; shows size, not population; the
  pollution box shows plague risk; religion sits under the luxuries; the
  governor opens the old panel.
- Trade Advisor: no "More" link or land and sea route notes, and no button of its
  own (F2 or the advisor faces).
- Research: no italic names for optional advances, no government or worker
  ability icons.
- Domestic Advisor: one number in each column where the original shows some
  pairs.
- Revolution: computer players, and a revolt forced by disorder, still pick
  their government when the anarchy starts.
- Foreign Advisor Trades and Details tabs: laid out from Civ III's text, with no screenshot
  of the original. Only Active lines; no Potential or Embargo ones.
- Foreign Advisor: embassy and Shift-click behaviour follows players' accounts,
  not a check against the original. The advisor's only intelligence is a
  rival's best unit.
- Cultural Advisor: a Faith column, from CivCraft's religion rules.

## Spaceship screen

- Launch: the tenth component wins at once, so LAUNCH never needs pressing.
  Civ III's manual and screen have a launch step.
- Capturing a capital does not destroy the ship being built there, as it does
  in Civ III.
- An advance named after "Needs" opens the research screen; Civ III opens the
  Civilopedia.
- View Space Race is laid out from Civ III's words, with no screenshot of the
  original. It lists rivals you have an embassy or a spy with.
- No launch or component sounds.

## Still reached through older panels

Religion.

## Choices to confirm

- Rivals' treaties with each other are visible once you have met both.
- Influence on the Cultural Advisor is read as the city's border level.

## Not verified

- The new screens have been checked from renders, not used with a mouse and
  keyboard.
- The city list was not re-rendered after unit icons moved to `units_32.pcx`.
- Info box: P (palace) and V (victory status) are drawn but inert, and Civ III's H (histograph) is missing, since those screens do not exist.
- Order buttons: Skip Turn (`UiAction::Skip`) works but has no button or key yet, and orders without a confirmed picture on Civ III's sheet show our icon on a plain button.
- Stack buttons are always shown; Civ III has a preference to hide them.
