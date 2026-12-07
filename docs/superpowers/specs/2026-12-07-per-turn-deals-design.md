# Per-turn deals

## Why

CivCraft should trade the way Civ III does. Today every deal is a one-off swap of
gold, technology, maps and cities. Civ III also has deals that keep flowing, such
as gold per turn for silk, and they shape diplomacy: they are worth protecting
and costly to break.

## Goals

- Trade gold per turn, luxury resources and strategic resources, alone or mixed
  with today's one-off items (for example a technology for gold per turn).
- The AI judges these offers, proposes them, and honours or breaks them.
- Small enough to test and review on its own.

## Not in this round

Contact, workers and a territory map as tradeable items; the Civ III negotiation
screen; the Trade Advisor and Trades tab; Trade Embargo and the other missing
treaties. The automatic city-to-city trade routes stay as they are.

## Approaches

- **A list of running deals (chosen).** Each accepted deal is a record: the two
  civilizations, what flows each way, and the turn it started. Several deals
  between one pair each keep their own term, and later screens can read the list.
- **A running total on each relationship.** Less code, but adding to a total
  blurs when its term ends and what counts as breaking it.

## Rules

- **Term.** A deal runs at least 20 turns, then continues until either side
  cancels. During the first 20 turns neither side can cancel it.
- **War** ends every deal between the two sides at once.
- **Breaking.** A side that ends a deal inside its first 20 turns, by declaring
  war or by failing to pay, is recorded as having broken it, using the AI's
  existing memory of breaches. Cancelling after the term is free.
- **Losing the means.** If the seller loses the resource, or the two capitals are
  no longer connected, the deal ends with no blame.
- **One-off items** in the same deal are never returned.
- **Who can trade.** Any two civilizations that can negotiate and are not at war.
- **Resources.** A copy is one tile of the resource connected to the seller's
  capital. A seller always keeps one copy, and each export uses one spare. An
  imported copy cannot be sold on. Resources need the two capitals connected.
- **What an import does.** The importer's cities connected to its capital count
  the resource as their own: luxuries make citizens happy and strategic
  resources allow units, subject to the usual technology.
- **Gold per turn.** A civilization cannot promise more than its net income last
  turn, after what it already pays. Payment happens at the start of the payer's
  turn. If the treasury cannot cover it, the deal ends and the payer has broken
  it.

## How it fits

- Offers (`Concessions`) gain gold per turn and a list of resources.
- A new deals list on the simulation is saved with the campaign. Old saves do not
  need to load.
- Imports are added in `connected_resources`, so happiness and unit
  requirements pick them up from one place. `resource_connected_to_city` must
  agree with it.
- Capital-to-capital connection reuses the trade network that trade routes use.
- The AI values a per-turn item over the 20-turn term: gold at a discount, a
  luxury by how many unhappy citizens it would help, a strategic resource by
  whether it unlocks units the buyer lacks. It offers spare resources for gold or
  other resources.

## Screens

On today's negotiation panel: gold per turn and each tradeable resource appear
among the items either side can add. The diplomacy panel lists running deals with
turns left, and shows **Cancel deal** once a term is over. A message announces
each deal that ends and why.

## Testing

Simulation tests for each rule above, the AI accepting and refusing, and a save
round trip; then long headless games to confirm deals happen and nothing slows
down; then a rendered check of the panel.

## Left to the builder

The AI's exact prices (tune from headless games), message wording and panel
layout.
