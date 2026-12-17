# Deals that keep running

Civ III style agreements that last beyond the turn they are made. The rules
live in `crates/civcraft-sim/src/sim/politics/diplomacy/deals.rs`.

## What a deal holds

Gold per turn, luxury and strategic resources, Right of Passage, Mutual
Protection, trade embargoes and military alliances. They can be mixed with
one-off items such as a technology. Each accepted offer is its own deal.

## Who can agree to what

Civ III Conquests Civilopedia (`GCON_Agreements`, `GCON_Embassies`):

- Right of Passage, Mutual Protection, trade embargoes, military alliances and
  introductions to other civilizations need an embassy, held by either side in
  the other's capital.
- Either side can supply the advance. Map Making allows Right of Passage,
  Writing allows military alliances, and Nationalism allows Mutual Protection
  and trade embargoes. See the [eligibility checks](civ3-rules-audit/diplomacy.md#eligibility).
- These are checked only when a deal is made. Losing an embassy later does not
  end a running deal.

## Term and endings

- Voluntary cancellation opens after 20 turns. On the exact expiry turn,
  a deal with no ongoing item on one side ends. A continuing deal keeps
  its original date and can be reviewed again.
- Computers check alliances, embargoes, protection and usable supplies.
  Two-way gold can continue. Against a person, a computer evaluates the
  remaining exchange and keeps acceptable terms.
- When a computer reopens a mixed peace agreement with a person, the
  payments end. Accepting renews peace alone. Confirming refusal or
  cancelling the mixed agreement explicitly declares war. See the
  [renewal rules](civ3-rules-audit/power-and-renewal.md#dip-06-renewal).
- War ends every deal between the two sides at once.
- If the seller loses a resource, or the two capitals are no longer connected,
  the ordinary deal ends. A failed resource in a peace bundle instead
  triggers war by the exporter. Older deals keep first claim on the copies
  that are left.
- If a payer cannot cover a payment, the deal ends and the payer has broken it.
- One-off items are never returned.

## Breaking a deal

Ending a deal inside its first 20 turns, by choosing war or missing a payment,
is remembered by other civilizations. A victim can refuse to trade immediate value
for a promise from the breaker. A witness can raise the asking price.
A pure gift or a one-off swap has no such exposure.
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

## How a leader judges an offer

[Player negotiations](civ3-rules-audit/routes-prices-and-timers.md#diplomatic-valuations)
use the recipient's price for each advance. For a city or worker, both
leaders' valuations count. The leader adjusts total and recurring costs
separately. A promise of future payments can trigger a reputation check
when the computer gives up immediate value. At a price of 80, offering
70 gets a neutral rejection and 71 gets a weak rejection. An offer of
80 is sufficient if the terms are legal and no direct credit refusal
applies. The [leader’s refusal](civ3-rules-audit/movement-refusals-and-sync.md#diplomatic-refusals)
can name the victim of a military, passage or trade breach even when
the adviser only reports total rejection. Computer-initiated proposals
retain their own selection policy.

## Asking the price

Ask what the computer wants for its items or what it will give for yours.
A quote fills the table. Accept it to trade, reject it, or edit it and
submit a fresh proposal. Acceptance checks that the original request
still produces those terms. Peace-only renewal allows accept or reject.

The computer adds a truncated tenth to a deficit. It tries noncash items
before cash and then per-turn gold. See the [pricing rules](civ3-rules-audit/targets-counters-and-turns.md#counteroffers)
for the reverse calculation, caps and rounding.
