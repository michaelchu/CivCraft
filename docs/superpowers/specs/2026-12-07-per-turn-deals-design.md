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

Contact, workers and a territory map as tradeable items; the Trade Advisor and
Trades tab; Trade Embargo and the other missing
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

Diplomacy uses Civ III's own screen and art, replacing our negotiation panel.

- `Art/Diplomacy/talk_offer.pcx` for talking with a leader.
- `Art/Diplomacy/counter.pcx` for building a deal: their offer on one side, ours
  on the other, the leader above and the replies between.
- `diplo_icons.pcx` and the arrows from the same folder, and the leader portraits
  from `Art/Leaderheads`.

Fixed 1024x768 like the other Civ III screens. Everything the old panel can do
stays reachable, including vassal offers. Running deals appear there with their
turns left, and a deal past its term can be cancelled. A message announces each
deal that ends and why.

## Order of work

1. Deal rules and the AI, with no screen changes.
2. The Civ III negotiation screen, with the new items on it.

## Testing

Simulation tests for each rule above, the AI accepting and refusing, and a save
round trip; then long headless games to confirm deals happen and nothing slows
down; then a rendered check of the panel.

## Left to the builder

The AI's exact prices (tune from headless games), message wording and panel
layout.
