# Workers connect cities

## Why

Civ III empires road their cities together, which shares resources between them
and lets civilizations trade. Our AI workers road a tile only when it improves
that tile, so typically 1 city in 8 to 17 reaches the capital, and AI resource
deals almost never happen.

## Goals

- AI workers, and the player's automated workers, connect cities to the capital,
  then luxury and strategic deposits, then reach toward a friendly neighbour.
- Normal tile work carries on alongside.

Not in this round: railroads, harbours, building in another civilization's land,
and new player commands.

## Approaches

- **Road jobs (chosen).** Hand the existing worker planner explicit road jobs, as
  spaceship resources already do. Predictable; some tile work happens later.
- **Score nudge.** Value roads between cities more highly. Smaller, but it can
  leave gaps, and one gap means no connection.

## Rules

- Jobs, in order: each city not linked to the capital (nearest first), each
  unlinked luxury or strategic deposit in our land, then the road to the border
  facing a civilization we know and are at peace with.
- A link uses the route needing the fewest new road tiles, through our own or
  unclaimed land that a worker can reach safely.
- Workers cannot enter another civilization's land, so two capitals connect once
  each side has roaded to the shared border. No friendly side builds for both.

## A rule change this needs

Today a city collects resources only along roads on its owner's tiles, so a city
across unclaimed land can never be supplied. In Civ III roads through unclaimed
land count. We will count them too.

## Testing

Simulation tests for each kind of job, their order, and the unclaimed-land rule;
then 200-turn games reporting how many cities reach the capital and whether
resource deals now happen, with speed within 20% of today.

## Left to the builder

How many jobs are open at once, so tile work is not starved (tune from games).
