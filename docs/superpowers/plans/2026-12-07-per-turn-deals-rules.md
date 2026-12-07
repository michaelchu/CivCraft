# Per-turn Deals, Stage 1 (Rules and AI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Civilizations can trade gold per turn and resources in 20-turn deals that the AI values, offers, prices and remembers being broken.

**Architecture:** Offer terms (`Concessions`) gain per-turn items; accepting such an offer appends a `Deal` to a saved `DealState`. The turn loop pays and ends deals, `connected_resources` adds imports, and the existing AI clause balance prices the new items.

**Tech Stack:** Rust; unit tests run with `cargo test --lib`; saves use bincode.

**Spec:** `docs/superpowers/specs/2026-12-07-per-turn-deals-design.md`

Stage 2 (the Civ III diplomacy screen) gets its own plan once this is in.

## Global Constraints

- A deal runs at least 20 turns (`DEAL_TURNS = 20`), then until either side cancels.
- No screen changes in this stage; the existing panel must keep compiling and working.
- Old saves need not load: bump `HEADER` in `src/sim/save.rs` once (`0x37` → `0x38`), no migration.
- Commit on `claude/per-turn-deals`; no pull request; do not merge or push to main.
- Run filtered tests while building; `scripts/check-rust.sh` once at the end.

## Review Focus

1. A seller's only road to a traded resource is pillaged: the deal ends, nobody is blamed, the importer's cities lose it the same turn (Task 4).
2. A capital is captured or moves: capital connection and copy counts follow the new capital, or deals end without blame (Task 4).
3. A civilization is eliminated with deals running: they vanish, no payments to or from the dead (Task 4).
4. Two offers in one turn promise the same spare copy or the same income: the second is refused (Task 3).
5. An old pending offer is accepted after the resource or income is gone: refused whole, no one-off item changes hands (Task 3).

## Shared test setup

Tests live in `src/sim/diplomacy/deals/tests.rs`. Task 1 adds this helper there; later tasks use it:

```rust
/// Players 0 and 1 at peace, capitals (with Palace) joined by road; player 0
/// owns `copies` connected Wine tiles.
fn trading_game(copies: usize) -> Simulation
```

Build it on `war_planning_game()`, making both players non-AI.

---

### Task 1: Resource copies and capital connection

**Files:**
- Create: `src/sim/diplomacy/deals.rs`, `src/sim/diplomacy/deals/tests.rs`
- Modify: `src/sim/diplomacy.rs` (`mod deals;`), `src/sim/buildings.rs` (`city_connected_resources`), `src/sim/trade_routes.rs` (visibility of `connected_trade_city_components`)

**Interfaces (Produces):**
- `Simulation::capital_of(&self, owner: usize) -> Option<&City>`: the city with `Building::PALACE`.
- `Simulation::capitals_connected(&self, a: usize, b: usize) -> bool`: same trade network component.
- `Simulation::resource_copies(&self, owner: usize, resource: Resource) -> i32`: distinct own tiles with that active resource on the capital's network; 0 without a capital.

- [ ] **Step 1: Tests**
  - `copies_counts_each_connected_tile`: `trading_game(3)` gives `resource_copies(0, Wine) == 3`, `resource_copies(1, Wine) == 0`.
  - `unroaded_tile_is_not_a_copy`: removing one tile's road gives 2.
  - `capitals_need_a_network`: `capitals_connected(0, 1)` is true, false after clearing the road between them.
- [ ] **Step 2:** `cargo test --lib deals::` fails (missing items).
- [ ] **Step 3:** Implement. Turn `city_connected_resources` into a flood that counts tiles per resource (`Vec<(Resource, i32)>`), with the existing function derived from it, so the two cannot disagree.
- [ ] **Step 4:** `cargo test --lib deals:: buildings::` passes.
- [ ] **Step 5:** Commit `feat: count resource copies and capital connections`.

### Task 2: Per-turn terms, the deal record and imports

**Files:**
- Modify: `src/sim/diplomacy.rs` (`Concessions`), `src/sim/diplomacy/deals.rs`, `src/sim/mod.rs` (field `deals: DealState`), `src/sim/save.rs`, `src/sim/save/schema.rs`, `src/sim/buildings.rs`

**Interfaces (Produces):**
- `Concessions { gold_per_turn: i32, resources: Vec<Resource>, .. }` with `set_gold_per_turn(i32)`, `add_resource(Resource)`, `remove_resource(Resource)`, `resources() -> &[Resource]`, `has_per_turn() -> bool`.
- `pub(crate) const DEAL_TURNS: i32 = 20;`
- `pub(crate) struct Deal { id: u32, parties: (usize, usize), gold_per_turn: [i32; 2], resources: [Vec<Resource>; 2], started: i32 }`: arrays are indexed like `TreatyOffer::terms` (what each side gives, ordered by player id).
- `pub(crate) struct DealState { deals: Vec<Deal>, next_id: u32, income: BTreeMap<usize, i32> }` (serde, saved).
- `Simulation::deals_between(a, b) -> impl Iterator<Item = &Deal>`, `Simulation::spare_copies(owner, resource) -> i32` = `max(copies - 1 - exported, 0)`, `Simulation::imported_resources(owner) -> Vec<Resource>`.

- [ ] **Step 1: Tests**
  - `spare_keeps_one_and_counts_exports`: 3 copies → spare 2; push a deal exporting Wine → spare 1.
  - `import_reaches_cities_on_the_capital_network`: with a deal sending Wine to player 1, their capital's `connected_resources` and `resource_connected_to_city` both report Wine; a second, unconnected city of theirs does not.
  - `imports_cannot_be_resold`: `spare_copies(1, Wine) == 0`.
  - `deals_survive_a_save`: encode/decode the campaign, `deals_between(0, 1)` is unchanged.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement. Imports are appended in `connected_resources` for cities in the same component as their capital; `resource_connected_to_city` goes through the same path. Clear `advisor_cache.memos().clear_connected_resources()` whenever the deal list changes.
- [ ] **Step 4:** `cargo test --lib deals:: buildings:: save::` passes.
- [ ] **Step 5:** Commit `feat: add per-turn terms, deal records and imports`.

### Task 3: Accepting an offer starts a deal

**Files:** `src/sim/diplomacy/offers.rs` (`execute_offer`), `src/sim/diplomacy/deals.rs`, `src/sim/turn.rs`

**Interfaces (Produces):**
- `Simulation::spare_income(owner) -> i32`: `max(income[owner] - gold per turn already promised, 0)`. `income[owner]` is the change in treasury over that player's own processing last turn, excluding deal payments, recorded in the `end_turn` player loop.
- `Simulation::per_turn_terms_valid(giver, receiver, terms: &Concessions, after: Pact) -> bool`: true with no per-turn items; otherwise `after != Pact::War`, `0 <= gold_per_turn <= spare_income(giver)`, resources unique, each with `spare_copies(giver, r) > 0`, and `capitals_connected` when any resource is listed.

- [ ] **Step 1: Tests** (set `income` directly)
  - `accepted_offer_records_one_deal`: gold per turn 5 for Wine → one deal, `started == turn`, no gold moves yet.
  - `mixed_offer_moves_one_off_items_at_once`: technology for gold per turn → tech transfers and a deal exists.
  - `cannot_promise_more_than_spare_income`: income 5, a first deal of 5 succeeds, a second of 1 fails.
  - `cannot_sell_the_last_copy`: 2 copies: first export succeeds, second fails.
  - `stale_offer_changes_nothing`: offer with lump gold + Wine; remove the spare copy; `execute_offer` is false and both treasuries are unchanged.
  - `no_per_turn_deals_at_war`: after war, false.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement: call `per_turn_terms_valid` in `execute_offer`'s validation loop and append the `Deal` after the one-off transfers.
- [ ] **Step 4:** `cargo test --lib deals:: diplomacy::` passes.
- [ ] **Step 5:** Commit `feat: start deals from accepted offers`.

### Task 4: Payments and endings without blame

**Files:** `src/sim/diplomacy/deals.rs`, `src/sim/turn.rs`

**Interfaces (Produces):**
- `pub(crate) enum DealEnd { War, Cancelled, Unpaid, ResourceLost, Disconnected }`
- `Simulation::end_deal(id: u32, end: DealEnd, breaker: Option<usize>)`: removes it and, when the human is a party, `add_event` naming the other civilization and why.
- `Simulation::advance_deals_for(owner)`: called in the `end_turn` loop before `process_player_cities(owner)`.

- [ ] **Step 1: Tests**
  - `payer_pays_at_the_start_of_their_turn`: 5 moves from payer to payee, once per `advance_deals_for(payer)`.
  - `unpaid_deal_ends`: treasury 4, owing 5: nothing moves, deal gone.
  - `lost_resource_ends_the_deal_without_blame`: remove the road to the last spare so copies < exports + 1; deal gone, importer's city no longer has Wine, `relationship_memory` grievance unchanged. Cancel the newest exports first.
  - `broken_connection_ends_resource_deals`: gold-only deals between them survive.
  - `new_capital_is_used`: move the Palace to a connected city: deal survives; to an unconnected one: ends.
  - `eliminated_civilization_leaves_no_deals`.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement. `advance_deals_for` first drops deals with dead parties, at-war parties (no blame) or failed resource conditions, then collects what `owner` owes.
- [ ] **Step 4:** `cargo test --lib deals:: turn::` passes.
- [ ] **Step 5:** Commit `feat: pay running deals and end the ones that lapse`.

### Task 5: War, cancelling and reputation

**Files:** `src/sim/diplomacy/pacts.rs` (`set_pact_state`, `cancel_pact`), `src/sim/diplomacy/relationships.rs`, `src/sim/diplomacy/deals.rs`, `src/sim/commands.rs`

**Interfaces (Produces):**
- `Simulation::cancel_deal(owner: usize, id: u32) -> bool` and `Command::CancelDeal(u32)` for the human.
- `Simulation::promise_distrusted(observer, other) -> bool`: `relationship_memory(observer, other).grievance >= caution_threshold` (40).
- Relationship incident `"deal_broken"`, sharing the `"pact_breached"` arm.

- [ ] **Step 1: Tests**
  - `declaring_war_early_breaks_the_deal`: `cancel_pact(0, 1)` to war inside 20 turns: deal gone; players 1 **and** 2 (who has met 0) report `promise_distrusted(_, 0)`.
  - `war_after_the_term_is_not_a_breach`: at `started + 20`, no distrust.
  - `allies_drawn_into_war_are_not_blamed`: deals ended by `set_pact_state` group changes record nothing.
  - `unpaid_deal_is_a_breach`.
  - `cancel_only_after_the_term`: `cancel_deal` false at `started + 19`, true at `started + 20`, no distrust.
  - `distrust_fades`: false again 36 turns later.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement. In `cancel_pact`, when the next state is War and not `forced`, end deals between the pair with `breaker = Some(owner)` before changing the relation; `set_pact_state(War)` ends them with `None`. `end_deal` records `"deal_broken"` for every observer in contact when `breaker` is set and `turn - started < DEAL_TURNS`.
- [ ] **Step 4:** `cargo test --lib deals:: relationships:: pacts::` passes.
- [ ] **Step 5:** Commit `feat: end deals on war and remember who broke them`.

### Task 6: What the AI thinks they are worth

**Files:** `src/sim/tech_trade.rs` (`ai_treaty_clause_balance`), `src/sim/diplomacy/deals.rs`

**Interfaces (Produces):**
- `Simulation::resource_value(buyer, resource) -> i64`, in gold over the term:
  - 0 if the buyer already has it;
  - luxury: `40 * (buyer cities on the capital network) + 40 * (their unhappy and angry citizens)`;
  - strategic: `200 * (unit kinds needing it that the buyer has the technology for)`.
- Clauses: receiving gold per turn `+ amount * 20 * 3 / 4`; giving it `- amount * 20`; receiving a resource `+ resource_value(owner, r)`; giving one `- resource_value(other, r) / 4`.
- `ai_treaty_clause_balance` returns `None` when the AI would receive a per-turn item from a side it `promise_distrusted`, or the terms fail `per_turn_terms_valid`.

- [ ] **Step 1: Tests:** one per formula with exact values from a fixture; `distrusted_side_cannot_pay_over_time_but_can_swap_once`; `luxury_already_held_is_worth_nothing`.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test --lib deals:: diplomacy:: tech_trade::` passes.
- [ ] **Step 5:** Commit `feat: price per-turn items for the AI`.

### Task 7: The AI proposes deals

**Files:** `src/sim/diplomacy/needs.rs`

**Interfaces:** consumes `resource_value`, `spare_copies`, `spare_income`, `accepts_negotiated_offer`.

- [ ] **Step 1: Tests**
  - `ai_sells_a_spare_luxury_for_gold_per_turn`: two AIs, one with 2 Wine: after `advance_proactive_trades_for`, a deal exists with Wine one way and gold per turn the other.
  - `ai_swaps_spare_luxuries`: each has a spare the other lacks.
  - `ai_offers_the_human_rather_than_imposing`: pending `treaty_offer`, no deal yet.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement `resource_negotiation(owner, other)` beside the map exchange: try a swap, then a sale at `gold_per_turn = max(value / 2 / 20, 1)` capped by the buyer's spare income.
- [ ] **Step 4:** `cargo test --lib deals:: needs::` passes.
- [ ] **Step 5:** Commit `feat: let the AI propose resource deals`.

### Task 8: Asking the price, and the verdict

**Files:** `src/sim/diplomacy/deals.rs`, `src/sim/client_api.rs`

**Interfaces (Produces, used by stage 2):**
- `Simulation::asking_price(other: usize, wanted: &TreatyOffer) -> Option<TreatyOffer>`: `wanted` holds the pact and their side; returns it with the human side filled so that the AI accepts, or `None` if nothing would do.
- `pub(crate) enum DealVerdict { Acceptable, Insufficient, Never }` and `Simulation::deal_verdict(other, offer: &TreatyOffer) -> DealVerdict`: `Acceptable` if the AI would accept; `Never` if it refuses outright or `asking_price` is `None`; else `Insufficient`.

- [ ] **Step 1: Tests**
  - `price_is_enough_to_be_accepted`: `execute_offer` succeeds with the returned offer.
  - `price_asks_for_no_more_than_we_have`: gold ≤ treasury, gold per turn ≤ spare income.
  - `refused_pact_has_no_price` → `None` and `Never`.
  - `asking_changes_nothing`: campaign encodes identically before and after.
- [ ] **Step 2:** Run, fail.
- [ ] **Step 3:** Implement. Fill in this order until accepted: lump gold, gold per turn, spare resources, technologies; then trim lump gold to the least that still passes.
- [ ] **Step 4:** `cargo test --lib deals::` passes.
- [ ] **Step 5:** Commit `feat: name the AI's price and judge an offer`.

### Task 9: Whole-game check

**Files:** `docs/CIV3_UI_OPEN_ITEMS.md`, `docs/SIMULATION_STATE.md`

- [ ] **Step 1:** `scripts/check-rust.sh` exits 0 (set `CIVCRAFT_SOURCE_DIR=$HOME/Documents/projects/CivCraft/source`).
- [ ] **Step 2:** Run `target/release/headless_sim --seed N --turns 200 --map-size small` for seeds 11 and 42. Both finish, take no more than 20% longer than main, and at least one shows deals starting and ending (add a trace line in `end_deal` and at creation if the report cannot show it).
- [ ] **Step 3:** In the open items, remove the per-turn deals entry and drop gold per turn and resources from the tradeable items; add `DealState` to the simulation state doc.
- [ ] **Step 4:** Commit `docs: record per-turn deals`.
