# Civilization III UI: open items

What the ported screens still lack or do differently, to be cleaned up later.
Screen art and layout are in [CIV3_UI_SCREENS.md](CIV3_UI_SCREENS.md). Update
this file in the pull request that opens or closes an item.

## Missing game rules

The screen cannot match until the simulation has these.

- The line colours for Mutual Protection and Trade Embargo on the Foreign
  Advisor are not checked against the original.
- Military Alliance terms beyond declaring war (the 20 turns, a separate peace
  breaking it) follow players' knowledge, not Civ III's text.
- Diplomacy screen: the advisor's other news pop-ups. The new groups' icons are
  guessed rows of `diplo_icons.pcx` (1 alliances, 2 embargoes, 4 contacts) and
  unchecked.
- The Trade Advisor does not yet give Civ III's advice to sign an embargo
  (`TRADEADVICEEMBARGO` in `script.txt`).
- Vassalage is not in Civ III; kept for now.
- Culture recorded per building. The Cultural Advisor shows each building's
  culture per turn where Civ III shows its accumulated value.

## Not built yet

- The Civilopedia; its button does nothing.
- Civ III's offer to play on after a game ends. The picture and the ranking
  lead back to the main menu.
- Setup screens: keyboard navigation.

## Differences from Civ III

- Era splash: the cross-fade and its timing, when `Era Change.wav` plays, that
  "What's the big picture?" opens the Science Advisor, which of the two lines
  each era shows, and "Sir" and "wise men" are not checked against the original.
- City screen: the eye button is not drawn; no founding date, corruption or waste icons, strategic resource
  counts, or upkeep and culture per improvement; shows size, not population;
  religion sits under the luxuries. The pollution box draws one sign for each
  percent chance of new pollution, which is our own scale.
- Resistance: the chances to resist and to be put down are our own. Resisters
  use the angry faces, the notices are in our words, and computer players do not
  garrison a city to end it.
- City Governor: managed production is our own chooser. It shares turns between
  the kinds (Often counts double) and picks a kind's strongest unit, or else its
  cheapest building. It does not guess from past orders, and never builds
  buildings outside the listed kinds, such as Barracks or City Walls. New cities
  start with "Manage citizen moods" on unless a default is set.
- Trade Advisor: no "More" link or land and sea route notes, and no button of its
  own (F2 or the advisor faces).
- Research: no italic names for optional advances, no government or worker
  ability icons.
- Domestic Advisor: one number in each column where the original shows some
  pairs.
- Foreign Advisor Trades and Details tabs: laid out from Civ III's text, with no screenshot
  of the original. Only Active lines; no Potential or Embargo ones.
- Foreign Advisor: embassy and Shift-click behaviour follows players' accounts,
  not a check against the original. The advisor's only intelligence is a
  rival's best unit.
- Foreign Advisor: by owner request (2026-12-12), a first click on a rival shows
  the lines from their side and a second click asks them for talks (Civ III
  opens talks on the first). The known leaders are spaced evenly round the ring.
- Cultural Advisor: a Faith column, from CivCraft's religion rules.

## Spaceship screen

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

- Save and load popups: their layout is CivCraft's own, the saves live in a
  `saves` folder, five autosaves are kept, and no ruler title precedes the
  leader's name on the Saved Game popup.
- Historical ranking: the scores that earn each of the fourteen titles, the
  speed of the climb and which of the warrior's animations answers which result
  are CivCraft's own.
- Demographics: Civ III does not publish its formulas, so all thirteen figures,
  which way each ranks, and the ordering of the Top 5 Cities by culture are
  CivCraft's own.
- The new screens have been checked from renders, not used with a mouse and
  keyboard.
- The city list was not re-rendered after unit icons moved to `units_32.pcx`.
- Info box: P (palace) is drawn but inert; there will be no palace view.
- Histograph and score: the power figure (attack, defense, citizens and tiles)
  is ours; a future technology's points are assumed; there is no bonus for
  winning early.
- United Nations vote: the eleven turns between elections come from players'
  accounts, how computer players vote is our design, and the result lines'
  layout has not been compared with Civ III.
- Order buttons: orders without a confirmed picture on Civ III's sheet show our icon on a plain button.
- Stack buttons are always shown; Civ III has a preference to hide them.
