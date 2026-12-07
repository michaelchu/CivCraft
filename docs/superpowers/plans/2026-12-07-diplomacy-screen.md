# Civ III diplomacy screen Implementation Plan

**Goal:** Replace our diplomacy panels with Civ III's screen, with per-turn items on it.

**Architecture:** The simulation hands the client one meeting view holding every
tradeable group, the table and the running deals. A new `client/diplomacy_screen`
module draws it at 1024x768 with Civ III art; the old panels are deleted.

**Spec:** `docs/superpowers/specs/2026-12-07-per-turn-deals-design.md` (Screens)

## Global Constraints

- Fixed 1024x768, centred over the map. Civ III art is never committed.
- Everything the old panels did stays reachable: accept, decline, cancel pact,
  release vassal, vassal offers.
- Old saves need not load.

## Review Focus

- A long group (many technologies or cities) must scroll, not overflow the column.
- Losing contact or an offer going stale while the screen is open.
- Gold amounts above the treasury or above spare income.
- Clicks must not reach the map under the screen.
- Cancelling a deal inside its first 20 turns must not be offered.

## Task 1: The meeting view

Files: `src/sim/client_views/diplomacy.rs`, `src/sim/client_views/mod.rs`.

Produces, on `DiplomacyMeetingView`: `civ_id`, `leader_name`, `civ_name`,
`attitude`, `pact_turns`, `can_cancel_pact`, `can_release`, `others: Vec<usize>`
(leaders the arrows step through), `deals: Vec<DealView { id, ours: Vec<String>,
theirs: Vec<String>, turns_left: i32 }>`; on `TreatySideView`:
`spare_income: i32`, `luxuries: Vec<Resource>`, `strategics: Vec<Resource>`
(spare copies, empty unless capitals are connected).

Tests: spare silk appears under the giver's luxuries only when connected; a
running deal lists both sides with 20 turns left, then 0 once its term passes.

## Task 2: The AI offers per-turn deals to the human

Files: `src/sim/diplomacy/needs.rs` and its tests.

Tests: an AI with a spare luxury the human lacks puts a per-turn offer to the
human; accepting it starts a deal.

## Task 3: The screen

Files: create `src/client/diplomacy_screen.rs` (art and drawing); modify
`assets.rs`, `mod.rs`, `actions.rs`; delete `government_view/diplomacy.rs` and
`government_view/treaty_offer.rs`.

- Art: `Art/Diplomacy/{talk_offer,counter,diplo_icons,uparrow,downarrow}.pcx`,
  portraits as in `NewGameArt::leaders`, `Art/SmallHeads/popupFOREIGN.pcx`.
- States: talking (`talk_offer`), table (`counter`), active deals.
- Columns: groups Agreements, Luxuries, Resources, Gold, Maps, Technology,
  Cities; empty groups greyed; the open group lists items indented, with arrows.
- Table: "We Want" / "We Offer", or "<Leader> Wants" / "<Leader> Offers" for
  their offer; clicking a line removes it; the 20-turn or war notice beneath.
- Replies: propose, accept, decline, "What would you need...?", goodbye.
  Bottom: Clear Table, New, Active.
- Gold: clicking lump sum or per turn opens an amount with -/+ steps, clamped
  to treasury or spare income.

Tests: a pure `groups(view, side, offer)` function: items already on the table
are left out; per-turn gold is absent with no spare income; a distrusted or
unconnected pair lists no resources. An amount clamp test.

## Task 4: Replies, advisor verdict, active deals

- `Command` unchanged where one exists (`CancelDeal`, `ProposeTreaty`).
- Advisor top right words `DealVerdict`: "This deal will probably be
  acceptable", "I doubt they will accept this", "They would never accept such a
  deal". Cache it with the draft; it is not cheap enough to run every frame.
- "What would you need" fills our side from `asking_price_view`, or says nothing
  would do.
- Active: each deal with turns left and Cancel once at 0; the pact with Cancel;
  Grant independence.

## Task 5: Review renders

Update the `ui_review.rs` scenes (`diplomacy`, negotiation, offer) to the new
screen, render them off screen and compare with the reference layout.
