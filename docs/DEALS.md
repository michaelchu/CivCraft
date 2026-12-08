# Deals that keep running

Civ III style agreements that last beyond the turn they are made. The rules
live in `src/sim/diplomacy/deals.rs`.

## What a deal holds

Gold per turn, luxury and strategic resources, Right of Passage, Mutual
Protection, trade embargoes and military alliances. They can be mixed with
one-off items such as a technology. Each accepted offer is its own deal.

## Term and endings

- A deal cannot be cancelled in its first 20 turns. After that either side may
  cancel it freely.
- An AI civilization ends its gold and resource deals when the term is over, so
  that they are priced again.
- War ends every deal between the two sides at once.
- If the seller loses a resource, or the two capitals are no longer connected,
  a resource deal ends with no blame. Older deals keep first claim on the copies
  that are left.
- If a payer cannot cover a payment, the deal ends and the payer has broken it.
- One-off items are never returned.

## Breaking a deal

Ending a deal inside its first 20 turns, by choosing war or missing a payment,
is remembered by other civilizations. While the grievance is high enough, the AI refuses offers
that rely on the breaker keeping a promise over time; one-off swaps still work.
The memory fades with the AI's other relationship memories. Making peace with an
alliance's target inside the term is remembered by the partner.

## Gold and resources

- A side can promise no more gold per turn than it earned last turn, counting
  what its deals already bring in and pay out. Payment is made at the start of
  the payer's turn.
- A copy is one tile of the resource connected to the seller's capital. The
  seller always keeps one, and each export uses another.
- Resources need the two capitals connected. An imported resource counts for
  the importer's cities connected to its capital.

## Asking the price

For something you want, the AI can fill in your side of the table with what it
would accept, or answer that nothing would do.
