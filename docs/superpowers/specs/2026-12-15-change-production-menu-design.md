# Change production from the map, and one build order

Approved by the owner on 2026-12-15.

**Why:** change a city's build without opening the city screen, and find items
in a predictable place. Today the lists follow raw catalogue order, with Wealth
in the middle.

## Order

1. Settlers, Workers, then Scouts and Explorers
2. Land military: defenders, attackers, artillery, other land units (Armies);
   strongest first in each
3. Naval, air, then missiles and nuclear weapons; strongest first in each
4. Improvements, cheapest first
5. Small Wonders, Great Wonders, spaceship parts; cheapest first in each
6. Wealth, always last

Ties are alphabetical. The city screen, the map submenu and the advisor's
production prompt share this order.

## Submenu

"Change production" appears when right-clicking an owned city. It opens on
hover or click, closes after a moment on another main menu entry, flips left near the screen edge and scrolls when long. It lists
only what the city can switch to now, marks the current build and shows turns
(none for Wealth). Picking an item uses the existing switch path, including the
wasted-shields warning. It is greyed out when nothing can be switched to, as
after a rush this turn.

## Approaches

- **Grouped by role (picked):** related items stay together and stay put.
- Alphabetical or cheapest first overall: scatters related items.
- By turns left: reshuffles as the city's output changes.

## Not included

Queueing from the submenu, and any change to what a city may build or to AI
choices.
