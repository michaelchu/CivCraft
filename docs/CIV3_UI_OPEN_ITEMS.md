# Civilization III UI: open items

What the ported screens still lack or do differently, to be cleaned up later.
Screen art and layout are in [CIV3_UI_SCREENS.md](CIV3_UI_SCREENS.md). Update
this file in the pull request that opens or closes an item.

## Missing game rules

The screen cannot match until the simulation has these.

- Right of Passage, Mutual Protection and Military Alliance treaties. The
  Foreign Advisor shows only war, peace (including ceasefire and armistice) and
  alliance, and one line for each pair.
- Diplomacy screen: the advisor's other news pop-ups; Military Alliance and
  Trade Embargo columns, until those treaties exist; leader animations (a still
  portrait is shown).
- Tradeable items: contact, workers and a territory map (we trade a sea map
  instead).
- Trade Embargo, wanted later. The Trade Advisor then also gets Civ III's advice
  to sign one (`TRADEADVICEEMBARGO` in `script.txt`).
- Vassalage is not in Civ III; kept for now.
- Culture recorded per building. The Cultural Advisor shows each building's
  culture per turn where Civ III shows its accumulated value.

## Not built yet

- Navigation: replace the floating top bar buttons with Civ III's three top-left
  buttons (`interface/menuButtons`).
- Civilopedia, standings, game over, message history, save and load.
- Setup screens: keyboard navigation.

## Differences from Civ III

- Trade Advisor: no "More" link or land and sea route notes, and no top bar
  button (F2 opens it).
- Research: no italic names for optional advances, no government or worker
  ability icons.
- Domestic Advisor: one number in each column where the original shows some
  pairs; no Mobilization box.
- Foreign Advisor, reported behaviour of the original to check: treaties between
  rivals show only with an embassy or spy with one of them (marked by a yellow
  dot, likely the small marker by some portraits); one click on a rival opens
  talks; Shift-click selects several leaders; Shift-right-click swaps who sits
  in a seat. We show every treaty and deal line between met civilizations.
- Foreign Advisor Trades and Details tabs: laid out from Civ III's text, with no screenshot
  of the original. Only Active lines; no Potential or Embargo ones.
- Foreign Advisor: a second click on the chosen leader opens talks; espionage
  is reached only from the top bar, so navigation work must keep a way in; no
  small markers beside portraits (meaning unknown);
  the advisor's only intelligence is a rival's best unit.
- Cultural Advisor: a Faith column, from CivCraft's religion rules.

## Still reached through older panels

Espionage, government, religion and the spaceship.

## Choices to confirm

- Rivals' treaties with each other are visible once you have met both.
- Influence on the Cultural Advisor is read as the city's border level.

## Not verified

- The new screens have been checked from renders, not used with a mouse and
  keyboard.
- The city list was not re-rendered after unit icons moved to `units_32.pcx`.
