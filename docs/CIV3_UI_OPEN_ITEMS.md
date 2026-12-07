# Civilization III UI: open items

What the ported screens still lack or do differently, to be cleaned up later.
Screen art and layout are in [CIV3_UI_SCREENS.md](CIV3_UI_SCREENS.md). Update
this file in the pull request that opens or closes an item.

## Missing game rules

The screen cannot match until the simulation has these.

- Right of Passage, Mutual Protection and Military Alliance treaties. The
  Foreign Advisor shows only war, peace (including ceasefire and armistice) and
  alliance, and one line for each pair.
- The Civ III negotiation screen. Per-turn deals (gold and resources over time)
  work in the rules and between computer players, but no screen offers or
  cancels them yet, and the AI does not offer them to the player until one does.
- AI workers rarely road their cities together, so AI capitals almost never
  connect and the AI seldom has resources it can trade.
- Tradeable items: contact, workers and a territory map (we trade a sea map
  instead).
- Trade Embargo.
- Vassalage is not in Civ III; kept for now.
- Culture recorded per building. The Cultural Advisor shows each building's
  culture per turn where Civ III shows its accumulated value.

## Not built yet

- Foreign Advisor Trades tab. The game does have trade routes between the cities
  of different civilizations, so the tab could show those.
- Trade Advisor.
- Advisor switcher: the portrait column (`SmallHeads/advisor_tab`).
- Navigation: replace the floating top bar buttons with Civ III's three top-left
  buttons (`interface/menuButtons`).
- Civilopedia, standings, game over, message history, save and load.
- Setup screens: keyboard navigation.

## Differences from Civ III

- Research: no italic names for optional advances, no government or worker
  ability icons.
- Domestic Advisor: one number in each column where the original shows some
  pairs; no Mobilization box.
- Foreign Advisor: Negotiate, Espionage and All civilizations buttons that the
  original does not have; no small markers beside portraits (meaning unknown);
  the advisor's only intelligence is a rival's best unit.
- Cultural Advisor: a Faith column, from CivCraft's religion rules.

## Still reached through older panels

Diplomacy talks, espionage, government, religion and the spaceship.

## Choices to confirm

- Rivals' treaties with each other are visible once you have met both.
- Influence on the Cultural Advisor is read as the city's border level.

## Not verified

- The new screens have been checked from renders, not used with a mouse and
  keyboard.
- The city list was not re-rendered after unit icons moved to `units_32.pcx`.
